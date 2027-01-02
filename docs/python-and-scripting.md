# Python and scripts

`pyst` is the public scripting extension interface. StokesForge is under pure
GPL-3.0-or-later: no additional permission covers scripts (the 1.0.0 exception
was withdrawn, #348). License and notices:
[`license-and-extensions.md`](license-and-extensions.md).

**There is no Python in the application process (#639).** The console, File ▸
Run Script File…, Run Again, the drop of a script and `stokesforge-cli run`
all run in a **separate Python process** (the *script runner*), the same kind
of process as an extension ([extensions](#extensions-a-python-file-in-its-own-process-616)).
A crash, a native endless loop or a memory blow-up in a script costs that process,
never the user's project. Two crates:

- **`stokesforge-script`** — the host side (`host/`: the engine thread, the
  dispatch of the operations a script asks, `ScriptError`), the Rust logic of
  each `pyst` operation (`bridge.rs`, `graph.rs`, `analysis.rs`…: it knows the
  model and talks to the actor), the messages ([`wire.rs`](#the-channel-to-the-runner))
  and the Python half, `python/pyst/` (the `pyst` package and the runner,
  embedded in the binary and written to disk at first use).
- **`stokesforge-extensions`** — what both kinds of Python process share: the
  framing, the launcher, and the uv-managed environment.

Both crates compile and test in the default `cargo build --workspace`: there is
no `python` feature, no vendored interpreter and no `PYO3_CONFIG_FILE` any more.
Tests that need a Python use a prepared test interpreter (see "What to know
before modifying").

## What these crates make true

> A Python script reads a column, writes another one **through the bus**, and
> `Ctrl+Z` undoes what the script just wrote.

One run is one `Script` undo group. The group is opened and committed **on the
host**; the script process never holds a write lock. If the process dies in the
middle of a run (a crash, `os._exit`, the operating system killing it), the host
**aborts** the group, so no half-written result is left, and tells the user in
one sentence ("Python stopped during the script, so its changes were undone").
The next run starts a fresh process (the console's variables are lost).

## Which Python the scripts run in

The scripts run in the **default environment** of StokesForge's own `uv`
([the extension rules](#which-python-an-extension-runs-in-638-a-trial) apply
word for word): a managed Python with numpy and scipy, never a system Python,
never a program found through `PATH`. It is **the same environment** as an
extension without a PEP 723 block (one hash, one folder), so preparing one
serves the other.

- The preparation (`UvEnvironment::prepare_default`) runs in the detached thread
  of the **first** run, never at start-up and never in `AppState::new`; it
  takes a few seconds the first time: a package carries the **base set**
  (below), so the default case works **offline**; a build made from the
  repository without `vendor/uv/python-dist/` downloads Python and the packages
  instead. The window shows its ordinary "running" status meanwhile.
- Folders, all under the data folder (`stokesforge_import::config_dir::python_dir()`,
  the one of the extensions): the interpreter and uv's cache, and the runner files
  (`runtime/`, written like the extension child by a content-hashed atomic
  install). The logs are in the logs folder: `script-environment.log` (the
  preparation) and `script.log` (the output of the runner process that the run
  does not capture: a C `printf`, a crash trace). `stokesforge-cli run` writes
  its `script.log` in `logs/` of the Python folder.
- **Override**: `STOKESFORGE_SCRIPT_PYTHON`, an absolute path to an interpreter,
  replaces uv. It is for tests and development (a fixed, already prepared
  Python, no network); the default path never reads `PATH`.
- The runner is started as `<python> -I -B -X utf8 …/pyst/_runner.py`: isolated
  (no `PYTHONPATH`, no user site), no bytecode written, UTF-8 mode on every
  system (a folder with accents is importable, `open()` without `encoding=` reads
  UTF-8: contract `tests/script_files.rs`). The host guarantees the death of
  the process with the application (`launch.rs`: `PR_SET_PDEATHSIG` on Linux, a
  job object on Windows).
- The packages are the default ones; the console has **no way to install
  more** (no `pip`, no PEP 723 block: **a block in a script file is ignored**).
  Extensions are the place for per-tool dependencies.

## The channel to the runner

`pyst` in the runner is a **pure-Python client** (`python/pyst/`, standard
library plus numpy for the arrays): every function checks its arguments,
sends one `call{id, op, args}` message and waits for the matching `reply`.
The **Rust logic of each operation still runs on the host**
(`host/dispatch.rs` decodes the JSON and calls `bridge.rs` and the others):
nothing of a calculation is rewritten in Python. The surface, its names,
signatures, exceptions and messages are the same as before (alpha API, same
frozen list, `PYST_API_VERSION` unchanged by this change).

The framing is **protocol 1** of `stokesforge-extensions` (`frame.rs`): a capped
length prefix, a JSON header with no non-finite number, then a block of
little-endian `f64`, bit for bit. The messages (`stokesforge-script/src/wire.rs`):

```text
child -> host                      host -> child
hello{protocol}                    hello{protocol}
started{generation}                run{generation, source, path?} + bytes
call{id, op, args} + f64 block     reply{id, ok, result | kind, message, warnings} + f64 block
done{generation, output, error…}   interrupt{generation}
error{kind, message}               shutdown
```

- **Text in the block.** A script's source, a file's bytes, the captured output
  and a traceback have no size limit, so they travel as bytes packed into the
  `f64` block (length in the header), never in the 1 MiB header.
- **Chunks.** A block larger than one frame (32M values, while a column may hold
  100M rows) is sent as several frames with `more: true` and the same `id`;
  `STOKESFORGE_SCRIPT_CHUNK_F64` lowers the chunk size so a test crosses a chunk
  boundary without moving gigabytes (`tests/host_chunks.rs`).
- **Generations.** The host numbers every `run`; `started`, `done` and `interrupt`
  carry the number, and the runner acts on an `interrupt` only while that very
  run is in progress: a Stop that arrives after the end of a run never hits the
  next one.
- **The runner is not an extension.** It has its own folder (`runtime/`) with
  its own copy of the protocol module, so `import pyst` fails in an extension
  and `import stokesforge_extension` fails in a script.

Output, `exit()` rules, the console's persistent namespace and the file-run
helper are all in the runner (below). Test: `tests/child_protocol.rs` (the
runner against a fake host).

## `pyst.analysis`: batches and global fit (#201)

`y` can be a list of handles: one multi-series calculation, as in the analysis
window (one Ctrl+Z, one Results row). `x` and `sigma` apply to all series (one
handle) or one per series (list of the same length; otherwise
`InvalidValueError`). The result of a batch is
`{"series": [{columns, values, errors, warnings}, …]}`, in the order of `y`;
a single handle keeps the flat dictionary. `fit(shared=['tau'])` fits globally.
Witnesses: `a_batch_is_a_single_multi_series_computation_undone_in_one_go`,
`a_malformed_batch_is_refused_with_a_message`.

### `pyst.analysis.fit`: models (#204)

`model=` accepts `linear`, `polynomial` (`degree`), `exponential`
(`A·exp(−x/τ)`), `exponential_offset` (with `y0`), `exponential2` (two
components and `y0`), `logarithm`, `power`, `gaussian`, `lorentzian`, or a
formula; a formula holding a number beyond the `f64` range (`1e400`, `1e-400`)
is refused by `fit` (`InvalidValueError`) and reported by `readiness` as
`bad_expression` (#438). `pyst.analysis.peaks(center_window=…)` bounds each center to ± this
distance from its starting position. Witness:
`the_three_exponentials_and_the_center_window_have_their_name`.

## numpy and scipy in scripts (#191)

The default environment carries numpy **and scipy** (the pinned set of
`stokesforge-extensions`, `environment.rs`). scipy serves `pyst` **scripts** (for
example `scipy.optimize.curve_fit` for a model that `pyst.analysis.fit` does
not offer); the interface and the menus never depend on it, all menu processing
is pure Rust (`stokesforge-analysis`). Witness: `stokesforge-script/tests/analysis.rs`,
`scipy_fits_an_exponential_from_a_script` (runs on the test interpreter).

## Arrays: copies in both directions

| Direction | Mechanism | Notes |
|---|---|---|
| Host → script (`column`) | one block of `f64`, read in the runner as a **read-only** numpy array (`frombuffer`) | a **bit-identical copy** (NaN, `-0.0`), never a view of the model: 10M points = 80 MB per read |
| Host → script (`values`) | JSON cells: `float` / `str` / `None` | copy |
| Script → host (write) | the array's bytes in the block, copied into a new `Vec<f64>` | copy |

Before this change `column` was a zero-copy numpy view of the model's buffer;
that cannot cross a process boundary, and shared memory was left for later (a
read costs one copy, a write already did). Consequences: an array read before a
write never shows the write (read it again); `a[0] = 1` raises `ValueError`
(the array is read-only); `None`, `""`, NaN and `-0.0` stay distinct through
`set_values`, because the block carries bits and the header carries the kinds
(NaN is never sent through JSON, where it would become `null`). Contract:
`tests/script.rs`, `b7` of the robustness batteries.

## Two flags and one thread

- the **engine thread** (host) owns the runner process and its channel, runs the
  jobs one after the other and answers the script's `call` messages while a run
  is in progress;
- a tiny **interruption thread** exists so that `ScriptEngine::interrupt`
  **never** blocks the caller (the interface): it sets a flag and sends one message.

**Two flags, not one**: `busy` is set by `run` **before** the work is sent (it
serves the `ScriptError::Busy` refusal); `running` is set when the runner sends
`started`, once it has **really entered** the script (for a file, after its
set-up). The distinction guarantees that an interruption requested while
`is_running()` is true can no longer be erased by the start-of-run reset.

In the runner, the script always runs on the **main thread**; a **reader thread**
owns the channel input, serves `interrupt` itself (the main thread may be inside
the script) and ends the process with `os._exit` the moment the host goes away.
`pyst` is refused in a thread the script creates (only the main thread talks on
the channel).

## Interruption (Stop), in two halves

The runner starts **without signal handling**: no `KeyboardInterrupt` is raised
by itself. Stop does **not** kill the process (the console's variables survive).

1. the **host** answers the next `pyst` call of the run with `interrupted`: it
   catches a script that loops while calling the API, at no extra cost;
2. the **reader thread** of the runner calls `PyThreadState_SetAsyncExc` (through
   `ctypes`) on the main thread, guarded by the **generation** of the run: it
   raises a `KeyboardInterrupt` at the interpreter's next check point and
   catches a **pure** Python loop. The request is held while the main thread
   is writing a frame (an exception in the middle of a frame would leave half
   a frame in the channel) and raised right after.

*Rejected*: a `sys.settrace` hook (a cost on every executed line, for a
granularity that is not needed), and killing the process (parity: variables and
the open group are kept).

**Limit stated honestly** (unchanged): neither half interrupts a long **native**
call. A numpy operation on ten million points runs to completion; the exception
is raised only on returning to the interpreter. A script that swallows
exceptions (`except: pass` in a pure loop) resists the second half, as before;
the first catches it as soon as it touches `pyst`. A Stop clicked while the
Python is still being prepared stays pending, is applied as soon as the run
starts, and is cleared at the start and at the end of every run.

## The `pyst` surface

The Python work package (#65) restates the API from the code; the v1
specification in the archive is historical. Batches #66 to #68 add navigation,
cell reading, project manipulation and native graphs through undoable commands.
No call depends on an active sheet or a window: the surface works with any
session, including a session without an interface. The authoritative list
(names, signatures, keys, values) is "Frozen API V1" below (versioned by `pyst.__api_version__`); the table below
describes its effects.

| Call | Result / effect |
|---|---|
| `root()` | handle of the root folder of the current project |
| `children(handle=None)` | list of handles of the direct children, in **model order** (not the Project Manager's sorted display, #425: an automatic folder is only *shown* sorted); without a handle, children of the root |
| `info(handle)` | detached dictionary: name, kind, parent, row count and column metadata |
| `values(handle)` | copied tuple of the stored cells, as `float`, `str` or `None` |
| `resolve(path)` | opaque handle resolved by the model's path grammar |
| `column(handle)` | numeric/datetime numpy array, a read-only bit-identical copy |
| `set_column(handle, values)` | numeric write of the same length through the commands, undoable |
| `create_workbook(name=None, parent=None)` | empty workbook in the requested folder, root by default; handle |
| `create_worksheet(workbook, name=None)` | empty sheet at the end of the workbook; handle |
| `create_column(worksheet, name=None, column_type="numeric")` | empty column at the end of the sheet; handle; types `numeric`, `datetime`, `mixed` |
| `rename(handle, name)` | renames the node, keeping its handle |
| `remove(handle)` | removes the node and its descendants, except the root |
| `set_values(handle, values)` | replaces the values and the length of this column only |
| `set_column_meta(handle, **metadata)` | changes only the named fields, preserving provenance; `formula=None` removes the formula **and its computed values** (like the interface), `keep_data=True` keeps them (#433) |
| `plot(y, x=None, *, graph=None, name=None, parent=None, **options)` | creates a native graph or adds a series to a graph; handle; without `x`, the X column to the left by role, otherwise the row index |
| `add_shape(graph, kind, x1, y1, x2, y2, *, panel=(0, 0), axis="left", line_color="", line_width=1.5, fill_color="")` | adds a graphic object in data coordinates; returns its rank in the layer `axis` names |
| `remove_shape(graph, index, *, panel=(0, 0), axis="left")` | removes the graphic object of this rank in the layer `axis` names |
| `undo()` | ends then undoes the current group, or undoes the last already ended group; `False` if the history is empty |
| `redo()` | symmetric to `undo()`: redoes the last undone entry; `False` if there is nothing to redo (and after writes by the same script, which clear the redo stack) |
| `save()` | saves at the project's current path; `InvalidValueError` if it has none (use `save_as`) |
| `save_as(path)` | saves at this path (text or `pathlib.Path`), which becomes the current path |
| `export_graph(graph, path, *, png_scale=4.0)` | exports a graph to `.svg`, `.pdf` or `.png` (unknown extension: `InvalidValueError`), same rendering as the application's export |
| `import_file(path, recipe=None)` | import into a new workbook, one undoable macro; handles of the created sheets (the sheet is named after the file, not "Raw Data": only the application's **One Workbook per File** marks its sheet, #488); an Origin project also brings its column formulas when they give Origin's values, the other formula columns keep their values and an `Origin formula:` line in their Comments, never a question (#556) |
| `set_graph(graph, *, panel=(0, 0), axis="left", unit="cm", **options)` | sets an existing graph through the Graph Properties keys ("`set_graph`" table below), sizes included (#399, in `unit`); **a single history entry**; unknown key, unit or refused value: `InvalidValueError`, nothing is written |
| `graph_size(graph, *, unit="cm")` | reads the size of a graph (#399): dict `width`, `height`, `plot_widths`, `plot_heights`, `plot_left`, `plot_top`, `fixed_size`, `layer_placement`, `layers`, lengths in `unit` (`cm`, `mm`, `pt`, `in`); never writes |
| `insert_rows(worksheet, at, count=1)` | inserts empty rows at row `at` (0 = at the top) in all columns of the sheet; `at` beyond the last row: `InvalidValueError` |
| `delete_rows(worksheet, at, count=1)` | deletes `count` rows from `at` in the columns of the sheet; `undo()` gives the cells back |
| `set_column_type(column, column_type)` | `numeric`, `datetime` or `mixed`; **destructive conversion** of the values the new type cannot represent (undoable); a formula column or a calculation output raises `InvalidValueError` (read-only column, #431) |
| `move(handle, parent, index=None)` | moves under `parent` at `index` among the other children (default: last; same parent = reorder); the handle stays valid; unsuitable parent, cycle, name taken or index out of range: `InvalidValueError` |
| `duplicate(handle, name=None)` | copies the object and its descendants into the same parent; handle of the copy; a sheet right after the original (`DuplicateWorksheet`), any other object at the end of the parent (`InsertCopy`); without `name`, "`<nom> copy N`" (first free N, English: the script is not translated); the root is refused; a lone formula column copied in its own sheet reads the same columns (`A+B` stays `A+B`, #433), a copy into another sheet reads `#REF` for its local references |
| `set_note(note, text)` | replaces the whole text of a note |
| `transpose_rows(worksheet, rows)` | `Command::TransposeRows` (#777): rows (0 = the first) of a sheet into its linked sheet "Sourceᵀ", created or completed; dict `{sheet, x, columns}` of handles, `columns` in the order of `rows`. It follows what the interface's sheet follows and stays linked; a script that needs to work on a row curve transposes it first. Refused (`InvalidValueError`, nothing written): not a worksheet, no row, a row past the last one, an x' on a column that is not Y (`stokesforge_core::x_prime_left_out`, shared with the interface), and every refusal of the command (text, partial x', ambiguous X values: no script door to "Follow row numbers", transpose by hand once). Warns when the sheet has no x' (`x` holds column numbers) |
| `settings(target)` | reads a Script Settings object (#548) as a dict in file order: `str`, `int` (exact, beyond 2^53), `float`, `bool`, `datetime.date` / `datetime.datetime` / `datetime.time` by the kind written in the file, lists, nested dicts for tables, a list of dicts for `[[x]]`. `target` is a handle (no path string is accepted, like every call of the surface; use `resolve()`). A handle that is not a Script Settings object, or a stored text that is not exact TOML (the object is kept as typed, decision U2), raises `InvalidValueError` naming the object, the line and the parser's reason; never writes |
| `set_settings(target, values)` | writes a dict (nested dicts for tables) into a Script Settings object (#548): a missing key is **created**, a wrong type for an existing key raises `InvalidValueError` naming the key and **nothing is written**, keys not named stay, comments and order stay, hints (choices, bounds) never refuse a script (the form shows the value in orange). One `SetScriptSettingsText` in the script's single group (one Ctrl+Z undoes the run); a write that changes nothing writes nothing (line endings aside: an object stored in CRLF is rewritten, in LF, only when a value changes, #571). A `[[x]]` list must have as many blocks as stored. There is no `create_settings` yet: the object is created in the interface (File ▸ New ▸ Add Script Settings) |

**Saving (#331).** `save` and `save_as` go through `SessionHandle::save`, like
the application: saving is not a command, touches neither the revision nor the
history, and handles stay valid. The script's group of writes is first
**committed** (commit point, like `undo`): the session refuses to write during
an open macro, and what was saved is no longer undone by a later error of the
script. The current path is not in the session: the engine carries it
(`ScriptEngine::set_project_path`, set by the application before each run with
the path of the open file; `pyst.save_as` changes it, and the application adopts
it at the end of the run). Without a host that sets it (CLI), the project has no
path before the first `save_as`.
`export_graph` reads the graph spec in a snapshot and writes with
`stokesforge-render-svg` (size from the frames and bands of the graph, `figure_size` (#394), fonts and Typst of the application, SVG text
left as text); `stokesforge-script` therefore depends on `render-svg`, which
pulls in neither egui nor winit.

### `pyst.analysis` (#181)

`readiness(kind, **options)` (#331) says, without reading any data or writing
anything, what is missing before a calculation (`Operation::readiness`): a dict
`ready`, `reason` (`needs_points`, `needs_zone`, `bad_expression`,
`no_parameter`, `invalid`) and an English `message`; `kind` is `baseline`,
`integrate` or `fit` with the options of the function of the same name (a `nan`
= not set yet), the other calculations (`combination` included) always being ready.

`combination(y, references, x=None, reference_x=None, *, non_negative=False,
fit_range=None, residuals=False, reference_columns=False, sigma=None, ...)`
(#644, API 0.14) is the Linear Combination Fit: `y` fitted as `w1*S1 + ... + wN*SN`
on 1 to 8 distinct reference columns (a handle or a list; `reference_x` one X
handle per reference, `None` allowed, or a single one), no background term. A
reference is interpolated on the X of `y`; the points outside it are left out
and counted (`count.out_of_reference`). `non_negative=True` holds every weight at
0 or above; a weight held at 0 has no entry in `errors`. The values are
`param.w1` ... `param.wN` (with their errors) and the fit statistics; the columns
`fit`, plus `residuals` and `reference.1` ... `reference.N` (the weighted references)
on request. 0 or more than 8 references, an analysed column among the references
or a reference picked twice raise `InvalidValueError`. Same calculation link as
the other analyses (the references are read live and recalculated with it).

Submodule of the Analysis menu calculations: `baseline`, `correct`, `smooth`,
`integrate`, `fit`, `peaks`, `reconvolve`, `deconvolve`. `smooth(y, x=None, *,
method="adjacent"|"savitzky-golay"|"median", window=5, window_unit="points"|"x",
order=2, replace_original=False)` (#324): `window` is an odd integer number
of points or, with `window_unit="x"`, a width in X units; the written column is
`columns["smoothed"]`. Each call describes an operation
on **one** Y column (handle, optional X) and records it as a project calculation
through `Command::AddCalculation`, in the script's group of writes: a
single `pyst.undo()` undoes it with its columns. Same `compute` as the
interface and same automatic recalculation (`auto_recalc`). The `keep_results`
parameter is accepted and ignored (#564): the values are always kept.
Return: a dictionary `{columns, values, errors, warnings}` with the stable keys
of the calculation crate (`"area.total"`, `"param.tau"`, `"peak.height.1"`…);
the warnings are in English. Long name, unit and comment of the output columns
are **those of the analysis window** (#256): a single rule,
`stokesforge_core::OutputName` (`Intensity (B-corr)`, `Baseline of B`,
`Peak 2 of B`…), the unit of the source, the family title as the comment;
`pyst` writes them through `english()`, so always in English. The name stays
frozen at creation (recalculation rewrites only the data). `peaks` has, like the
window, `peak_columns=True` (one column per peak `peak.N` and the background
`background`) and `sum_column=True` (the sum `peaks_sum`); the other helper
columns follow `keep_baseline`, `cumulative`, `normalize`, `residuals`.
`reconvolve` has, like the window, `background="before_rise"` (default: the
background is fixed at the mean of the signal before the rise of the response,
over the whole curve; `rise=` types that limit in X, `None` finds it from the
response), `"none"` (fixed at 0) or `"fitted"` (fitted, as before 0.13); with no
signal point before the rise the background is 0 and `warnings` says so
(#645). `reconvolve` and `deconvolve` also take `subtract_response_floor=True`
(API 0.15, #658): `True` subtracts the constant floor of the response (the mean of
its points before its own rise, found by reading back from its peak to where it leaves its floor by 1 % of its height, or at
`response_rise=` typed in the response's X) before it is normalized; the values
`stat.response_floor` and `count.response_floor_points` report it. With no
response point before its rise nothing is subtracted and `warnings` says so.
**Limits**: one series per call (no batch, no global fit).
Contract: `stokesforge-script/tests/analysis.rs`. The dependency of `script` on
`stokesforge-analysis` is declared in its allowlist (`no_ui_dependency.rs`).

The constant baseline (#211) is called with
`pyst.analysis.baseline(y, x, method="constant", points=[(x0, y0)])`, or with
`zones=[(x_min, x_max)]` for the mean of the finite Y values of this inclusive
zone. Exactly one point **or** one zone is required, not combined. Like the
other baselines, `op="subtract"` subtracts the background and `op="divide"`
normalizes by this background; dividing by zero produces missing values.
Both methods are recorded with their settings in the `.stf`.

### Writes and undo of a script (#67)

Writes go through the commands the application already uses.
The first mutation opens an exclusive `MacroKind::Script` macro; later
mutations, imports included, join this group. On success, a single Ctrl+Z
undoes the whole run (label "Run Script"). An uncaught exception or a
requested interruption undoes the mutations of the current group and preserves
the previous history, redo included. A caught error lets the script continue
and commit its other writes.

A read-only script opens no macro. From the first mutation, other clients can
no longer write, save or load during the group; reads remain possible. The
engine always has a client identity distinct from its caller, even if the
caller passes it a clone of its handle. Mutations revalidate the epoch after
acquiring the macro; cell writes still carry `expected_version` (see "Read
version" below).

### Read version (#312)

Two mechanisms, which share the same version comparison:

- **Version read, kept by default.** `pyst.column` and `pyst.values` keep the
  `version` of the column read (same snapshot as the values), in a
  `(nœud, époque) → version` table of the script context, which survives from one
  console input to the next. `set_column` / `set_values` require this
  version: if the column has changed since (interface edit, other client), the
  write is refused at once with `ConcurrentWriteError`, without retry and
  without overwriting the edit. After a successful write, the kept version
  becomes the new version: two successive writes succeed. `pyst.undo()` forgets
  all the kept versions.
- **Optional `expected_version=`** (keyword) on `set_column` and `set_values`:
  it replaces the kept version. `pyst.info(h)['column']['version']` gives the
  current version; `pyst.info` keeps nothing. Priority: argument, then kept
  version, then current version.

Known limits: a column **written without a prior read** is not protected
(current version); a column **B read to compute A** protects only B, the write
of A stays unprotected if A was not read. The version covers only type and
values (invariants 8 and 11), not name or metadata. Accepted asymmetry: no value
is filtered on write, an `inf` written by a script is stored as is, whereas
import converts it to NaN or to text.

`pyst.undo()` remains usable during a script: it ends the current group then
undoes it entirely. It is an explicit commit point; a later write opens a new
group, and a later failure does not undo the history operations already
requested. Two successive writes before `undo()` are therefore undone together.

`set_column` keeps its strict numpy contract: float64, one dimension,
unchanged length, non-contiguous arrays accepted and non-empty mask refused.
`set_values` also replaces the length, by composing `SetCells` then
`DeleteCells` to remove the tail; identity, type, metadata and the other
columns stay unchanged. No tail deletion precedes the validation of the write.
The write and the tail deletion are wrapped in a nested macro (`abort_macro` if
the second fails): everything succeeds or nothing is left. The read version
follows the same rule as `set_column`.

`set_values` accepts a 1D numpy float64 array (same checks) or an iterable of
`float`, `int`, `str`, `None`. Python integers outside [-2⁵³, 2⁵³] are refused:
convert explicitly if the loss of precision is intended. `True` and `False` are
refused (`InvalidValueError`, column unchanged): convert explicitly to `int` or
`float`. A numeric/datetime column refuses text and translates `None` to NaN; a
mixed column keeps each cell as is (`None`, `""`, `"12"`, NaN and -0.0 are
distinct). Inputs are copied. Dates are POSIX timestamps in seconds.

Automatic names come from the model (`BookN`, `SheetN`, column letters). Name
length (255 characters), reserved characters, uniqueness and parent kinds keep
the model's rules. The cap of 100,000,000 rows is shared with the model and
checked before copying a numpy array; an iterable is also bounded while it is
copied. Creations return empty objects; for text data, create a `mixed` column,
then call `set_values`.

`set_column_meta` accepts `role`, `long_name`, `unit`, `comment`,
`display_format`, `formula` and `keep_data`. Values are strings, except
`formula=None`, which removes the formula **and the values it computed**, in one
history entry (like the interface, #236; the column is then empty and writable),
and `keep_data`, a bool: `formula=None, keep_data=True` keeps the values as plain
data. `keep_data=True` without `formula=None`, or a non-bool, raises
`InvalidValueError` and writes nothing (#433). Removing the formula of a column
that has none leaves its data alone. The roles are those of `info`.
The formula is written **in column letters** of the column's sheet
(`formula="A * 2"`; a column letter is normalized to capitals) and is read the
same way. The grammar is that of the interface (`^`, functions such as
`sqrt(A)` or `round(B, 2)`, comparisons and `if`, #401: manual, "Formula
syntax"). **Every badly written formula** raises `InvalidValueError` (raw
English) without writing anything: a letter that designates no column of the
sheet, the column itself, a loop, `#REF`, an unknown function, a wrong argument
count, a number out of range and a syntax error (`A +`, #433). The script reads
strictly where the interface field keeps the text and frames it. A range with a
decimal comma (`max(B,1,5)`) stays a range, as typed: no rewrite and no warning
(#321, #433). The script never handles
identifiers: the stored text of the formula is not rewritten by another field
(changing `unit` of a column whose formula displays `#REF` succeeds).
`type` and `version` stay read-only. A formula column refuses direct writes.
Setting a formula triggers the existing recalculation, which can change the
column type to carry calculation failures; removing the formula does not
convert this type back automatically.

```python
import numpy as np

x = pyst.column(pyst.resolve("[Book1]Sheet1!A"))
book = pyst.create_workbook("Results")
sheet = pyst.create_worksheet(book, "Computation")
result = pyst.create_column(sheet, "Signal")
pyst.set_values(result, np.asarray(x * 2, dtype=np.float64))
pyst.set_column_meta(result, role="y", long_name="Doubled signal", unit="mV")
# A single Ctrl+Z removes this workbook and all its data.
```

Contract: `crates/stokesforge-script/tests/mutations.rs` (creation, lengths,
exact cells, undo/redo, refusals, epochs, interruption and imports).

### Native graphs (#68)

`pyst.plot(y, x)` references the model's columns and creates a graph at the
root. Without `x`, each `y` takes the nearest X-role column to its left in its
sheet (Xn for a `y` of role Yn: X2 for Y2, X3 for Y3…), like the window
(`stokesforge_core::compose::x_for`, #257); the abscissa is the row index
only if the sheet has no X column to the left. **Change from #257**: before,
`plot(y)` without `x=` always gave the row index, even when a column
has the X role. An explicit `x=` keeps priority, role or not. `parent` accepts a
folder, `name` chooses the name (otherwise `<workbook> plot`, `<workbook> plot 2`… numbered after the highest existing number, after the workbook of the first series, `GraphN` if there is none). `graph=g` adds
a series to the first panel of an existing graph and keeps its other
panels, series and settings; `name` and `parent` are then refused. One call
adds one series, or several if `y` is a list of columns: these series form a group (§ Series groups, #196).
Without a `title` option, a new graph has no title; the graph name
serves to identify its window, not to title the figure (#103).

| Option | Values |
|---|---|
| `plot_type` | `line`, `scatter`, `line_scatter`, `bar`, `histogram`, `error_bar` |
| `color` | `#RRGGBB` or `#RRGGBBAA`, line and symbol (list: one color per series, string: all); shared palette otherwise |
| `line_style`, `line_width` | `none`, `solid`, `dash`, `dot`, `dash_dot`; finite positive width |
| `symbol`, `symbol_size` | `none`, `circle`, `square`, `triangle`, `diamond`, `plus`, `cross`; finite positive size |
| `label`, `title`, `x_title`, `y_title` | strings with explicit Typst markup |
| `x_scale`, `y_scale` | `linear`, `log` (or `log10`, the same base-10 scale), `ln`, `log2`, `reciprocal`, `offset_reciprocal`, `probability`, `probit` or `logit` (#656: `ln` and `log2` place the points like `log`; only the ticks, at powers of e and of 2, differ; `reciprocal` works on -1/x, `offset_reciprocal` on -1/(x + offset); `probability`, `probit` and `logit` take fractions strictly between 0 and 1). Enumeration `axis_scale`; `scale` (`linear`, `log`) is that of `color_bar`. `plot` and `set_graph` give one Python `UserWarning`, in English, when the call raises the number of points a scale hides (a point outside the domain; #684): `"3 points are hidden: outside the domain of an axis scale"` |
| `x_scale_offset`, `y_scale_offset` | finite number, the offset of `offset_reciprocal` (273.15 by default; no effect on another scale, but kept). Refused if the written bounds then lie on both sides of `-offset` |
| `x_from`/`x_to`, `y_from`/`y_to` | both bounds together, finite and different, positive on a log axis; `from > to` draws the axis reversed; automatic range otherwise on a new graph |
| `axis` | `left` (default) or `right` (#769): the curves and the Y options go to the right Y axis layer of the panel, created if missing (see "`axis` and the right Y axis layer" below); the X options stay on the panel |
| `x_error`, `y_error` | handles of the error columns; without them, each `y` takes the first X Error / Y Error column to its right, before the next Y (`compose::errors_for`, #360); `None` goes without |
| `histogram_bins` | integer from 1 to 65,536 |
| `symbol_every` | positive integer: one symbol every N points, counted by data row (default 1 = every point); only drawn for the types that draw symbols (#547) |

A new graph (no `graph=`) whose `x_title` / `y_title` is not given gets the application's default axis titles (#506, `stokesforge_core::resolve::with_default_axis_titles`): the Typst template that reads the column. A title given, even `''`, wins.

The automatic label comes from the column and stays literal text: metadata
containing markup is not interpreted. Titles and labels given explicitly use
Typst, like the application's properties.
An unknown option, an invalid range or a wrong target is refused.
Handles and parameters are validated before the mutation; broken references
are detected with their epoch. The `AddGraph` and `SetPlotSpec` commands join
the same `Script` group as the column writes.

```python
x = pyst.resolve('[Book1]Sheet1!A')
y = pyst.resolve('[Book1]Sheet1!B')
g = pyst.plot(y, x, name='Graph1', title='$x^2$',
             plot_type='line_scatter', color='#123456', x_title='Time (s)')
pyst.plot(y, x, graph=g, line_style='dash', label='Second series')
```

Contract: `tests/graphs.rs` compares the exact `PlotSpec` and the shared SVG,
with a different witness and Typst; it also covers adding, rollback,
persistence and invalidated references. The native rendering
is not involved (the Matplotlib spike was dropped with the embedded Python).

`pyst.add_shape(g, "arrow", 0, 0, 5, 5, line_color="#aa3311")` places an object
(`rectangle`, `ellipse`, `line` or `arrow`, tip at `(x2, y2)`) in data
coordinates of the base layer of the `panel=(ligne, colonne)` cell (the ordinary layer, never an overlaid layer, #167), above the others, and returns
its rank. `axis` is `left` or `right` (the panel's right Y axis layer, created if missing; the rank is then the one in that layer). An empty line color is
automatic, an empty fill color means no fill.
`remove_shape` removes this rank (`axis="right"` for an object of the right Y axis layer); the following objects move down one rank.

These #76 calls join the same `Script` macro, even if they are the
first mutation of the run. An error or interruption therefore also undoes
the additions and removals of objects. Kind, epoch and panel are revalidated
after reservation; no concurrent client can overwrite the spec during this
write. Non-finite coordinates, an invalid type, axis, style or rank
are refused without mutation. Contract: `tests/script.rs` and `tests/graphs.rs`.

### `set_graph` and workbook editing (#331, batch 2)

`set_graph` writes the `PlotSpec` through a `SetPlotSpec` (like `plot`, series
groups and `add_shape`): **a single history entry** whatever the number of
keys, and a call that changes nothing writes nothing. All keys
are read and validated before writing. The list lives in one place,
`SET_GRAPH_OPTIONS` (`stokesforge-script/src/set_graph.rs`), which the surface
test will read. The Y keys target the `axis` axis (`left` by default, `right`):
with `right` they set the Y axis of the panel's right Y axis layer, created if
missing (a script may set the axis before its first curve; `y_visible=False`
hides that axis and moves no curve). The X and graph keys are unchanged, and a
call without a Y key creates nothing.

| Key | Value |
|---|---|
| `title`, `panel_title`, `x_title`, `y_title` | strings (Typst markup for the titles) |
| `title_visible`, `stale_warning`, `decimal_comma` | booleans (graph) |
| `text_font`, `text_scale` | the graph font (a family name, `""` = the bundled default) and the text scale (percent, 25 to 400, refused outside; `None` = 100 %) of Graph Properties › General (#545): the default of every text left on Auto (titles, tick numbers, legend, colour bar, new free texts). A text with its own font or size keeps it: the scale does not multiply a size set by hand. Added to `PYST_API_VERSION` 0.11 |
| `title_color`, `background` | `#RRGGBB` or `#RRGGBBAA`; `""` = automatic (title) or white (background) |
| `text_color`, `axes_color` | `#RRGGBB`; `""` = automatic. The graph-level colours (#550, General tab « Text color » and « Axes color »): they write only the graph's own fields, so a part (axis title, scale, free text, layer title, legend) with its own colour keeps it and the parts left on automatic follow. There is no read-back |
| `x_scale`, `y_scale` | `linear`, `log` (or `log10`, the same base-10 scale), `ln`, `log2`, `reciprocal`, `offset_reciprocal`, `probability`, `probit` or `logit` (#656: `ln` and `log2` place the points like `log`; only the ticks, at powers of e and of 2, differ; `reciprocal` works on -1/x, `offset_reciprocal` on -1/(x + offset); `probability`, `probit` and `logit` take fractions strictly between 0 and 1). Enumeration `axis_scale`; `scale` (`linear`, `log`) is that of `color_bar`. `plot` and `set_graph` give one Python `UserWarning`, in English, when the call raises the number of points a scale hides (a point outside the domain; #684): `"3 points are hidden: outside the domain of an axis scale"` |
| `x_scale_offset`, `y_scale_offset` | finite number, the offset of `offset_reciprocal` (273.15 by default; no effect on another scale, but kept). Refused if the written bounds then lie on both sides of `-offset` |
| `x_from`/`x_to`, `y_from`/`y_to` | both together, finite and different, positive on a log axis; `from > to` draws the axis reversed (and marks the axis as inverted, #344); switch the framing to manual |
| `x_auto_range`, `y_auto_range` | `True` computes the automatic range **once**, with the default margins (a script has no preferences), and writes it as From/To (#529): the axis does not follow the data afterwards (contradictory with bounds given in the same call). Like every graph written by a script (`plot`, `set_graph`, series groups), a new axis range is frozen at the write; a surface of keys unchanged, so `__api_version__` does not move |
| `x_reference_lines`, `y_reference_lines` | list (#665) of finite numbers or dicts: the data values of the axis's reference lines, **replacing** the list (`[]` clears it). A dict `{"value": 0, "color": "#cc0000", "line_style": "dash"}` also sets the colour (hexadecimal RGB or RGBA; empty, the default, is the axis colour faded) and the dash (`solid`, the default, `dash` or `dot`) of its line (#686, `PYST_API_VERSION` 0.21). Y follows `axis` (left or right, like the grid keys); a mirror axis has none. A value the axis scale cannot place (0 on a log axis) is kept and not drawn. A non-list, any other item, an unknown dict key, a bad colour or dash is refused with `InvalidValue`; nothing is changed. Added to `PYST_API_VERSION` 0.16 |
| `x_tick_label_notation`, `y_tick_label_notation` | `"automatic"` (the writing of the scale, the default), `"decimal"` (written in full), `"scientific"` (1.5×10⁶) or `"engineering"` (SI prefixes: 250k, 1.5M, 3.3µ) (#689). Y follows `axis`. Ignored (kept) on `ln` and `probit`. Any other name or a non-string is refused with `InvalidValue`, listing the four; nothing is changed |
| `x_tick_label_digits`, `y_tick_label_digits` | whole number from 1 to 10 (#689): significant digits of the tick labels written in `"scientific"` and `"engineering"` notation (1.5×10⁶, 1.50M), 2 by default, zeros kept, plain rounding. A float, a bool, 0 and 11 are refused. Y follows `axis` |
| `x_tick_label_factor`, `y_tick_label_factor` | finite number above 0 (#676): what the tick labels are multiplied by (0.1 reads 10 with 100); 1 by default. Only the text moves: the data, `x_from`/`x_to` and `x_reference_lines` stay data values (Graph Properties shows them times the factor). Read on `linear`, `reciprocal`, `offset_reciprocal`, `probability` and `logit`; kept but ignored on `log`, `ln`, `log2` and `probit`. Y follows `axis`. Zero, a negative, a non-number or a non-finite value is refused with `InvalidValue`; nothing is changed. Added to `PYST_API_VERSION` 0.18 |
| `x_top_unit`, `x_top_title` | the top axis of an ordinary layer in a unit derived point for point from the bottom axis (#657): `x_top_unit` is `"same"` (the top repeats the bottom, the default), `"nm_to_wavenumber"` (1e7 / x), `"nm_to_ev"` (1239.84 / x), `"wavenumber_to_nm"` (1e7 / x), `"wavenumber_to_ev"` (x × 1.23984e-4) or `"ev_to_nm"` (1239.84 / x); any other name is refused with `InvalidValue`, nothing is changed. A unit turns the top mirror on (`Show mirror axis`). A unit other than `"same"` is also refused with `InvalidValue` (nothing changed) when the bottom scale is neither `linear` nor `log` (a scale given in the same call counts), when the targeted layer is an overlaid one, or when an overlaid layer of the cell holds the top side. `x_top_title` is the title written above the top numbers, empty by default. The top ticks fall on round values of the derived unit; the bottom's `x_tick_label_factor` does not apply there. Added to `PYST_API_VERSION` 0.19 |
| `x_inverted`, `y_inverted`, `x_grid`, `y_grid`, `x_visible`, `y_visible` | booleans; `x_inverted=True` on increasing bounds swaps them (the direction is read from their order, `AxisSpec::orient`, #344); the surface itself does not change |
| `legend_curves` | `"plot"` (default): the legend lists the curves of the `panel` panel's plot; `"figure"`: it lists the curves of every plot and the legends of the other plots are not drawn, one line for curves of different plots with the same text and line sample (#775). Applied before the other `legend_*` keys. Added to `PYST_API_VERSION` 0.25 |
| `legend_visible`, `legend_position` | boolean; `top_left`, `top_right`, `bottom_left`, `bottom_right`. Every `legend_*` key sets the legend that lists the curves of the `panel` panel: its plot's one (an axis layer has none), or the figure's (#775) |
| `legend_text_from`, `legend_template` | the header row the legend entries read (`long_name`, `comments`, `x_prime`, `units`, `short_name`, `long_name_units`, `long_name_comments`, `custom`); the Typst template of `custom`, which reads the string variables `long-name`/`ln`, `short-name`/`sn`, `units`/`u`, `comments`/`c`, `x-prime`/`xp` (#499) |
| `legend_frame` | boolean; `False` hides the frame (a new graph is created without one, #507) |
| `legend_frame_color`, `legend_background` | `'#RRGGBB'` or `'#RRGGBBAA'` (background only: opacity); `''` = automatic (the frame takes the ink, the background the panel's) |
| `legend_frame_width`, `legend_row_gap`, `legend_column_gap`, `legend_swatch_length` | lengths in **points**, whatever `unit` says (#507): the frame thickness (0.25 to 400), the gap between two rows and between two columns (0 to 400), the length of the line sample (4 to 400); refused outside, never brought back |
| `legend_columns` | integer from 1 to 1000; entries fill down first, then the next column; capped at the number of entries |
| `plot_width`, `plot_height` | the plot area of the column (width) and of the row (height) of `panel`, a finite number in `unit`, from 1.27 to 70.56 cm (36 to 2000 pt); refused outside, never brought back (#399) |
| `plot_left`, `plot_top` | distance from the image edge to the first plot area, `None` = Auto, otherwise from 0 to 70.56 cm; a value below what the axes need is kept and drawn raised to it, as in the application (#399) |
| `fixed_size` | boolean, "Figure size = Fixed" (#399); works in both placements |
| `figure_width`, `figure_height` | the total size of the image, a finite number in `unit` (#407): the frames follow in proportion, **applied last** in the call, refused with the range the graph allows (smallest frame 36 pt, largest 2000 pt, plus the bands around them) outside it, never brought back; not combined with `plot_width` / `plot_height` |
| `layer_placement` | `grid` or `free` (#411): switches the placement as Graph Properties does, **first in the call** (`panel` is read in the placement the graph has when the call starts) |
| `layer_left`, `layer_top` | free placement only: position of the plot area of `panel` in stable page coordinates, in `unit`, may be negative, at most 352.78 cm either side of the origin; refused beyond, never brought back (#411) |

**Sizes (#399).** The five size keys read their numbers in `unit`, a keyword of
`set_graph` (`"cm"` by default, `"mm"`, `"pt"`, `"in"`), **never** the unit of
the Preferences: a script gives the same figure on every machine. They go
through the setters of the interface (`compose::set_frame_size`,
`set_figure_offset`, `set_fixed_figure`), in the same `SetPlotSpec` as the
other keys. The size of the image itself is set by `figure_width` and
`figure_height` (#407, below), or follows the plot areas and the axes, titles
and legend around them. A graph from an old file
(no stored plot area) is given the ones it is drawn with first, in the same
history entry (#394, G7); a call that then changes nothing writes nothing and
the graph stays as it was. A graph too large to store its plot areas (more
cells than the layout handles) refuses a size key with `InvalidValueError`.
**Free placement (#411).** `layer_placement="free"` switches like Graph Properties
(a legacy graph is given its frames first, every layer takes the frame the grid
draws it with, nothing moves); `layer_placement="grid"` puts the layers back in
rows then columns (`compose::set_grid_placement`, L7 then C4). The shared switch
is `stokesforge_render_svg::set_layer_placement`, used by Graph Properties too.
In Free, `plot_width` and `plot_height` set the frame of the layer
`panel=(row, column)` only, `layer_left` and `layer_top` its position in page
coordinates (the stored value, as the Position fields show it; Top excludes the
title band), `fixed_size` works, and `plot_left` / `plot_top` (hidden in Free in
the application) are refused with a message naming `layer_left` / `layer_top`.
On the regular grid `layer_left` / `layer_top` are refused. Everything is
validated before the first write; a switch and its other keys are a single
history entry, and a call that changes nothing writes nothing.

**Total image size (#407).** `figure_width` / `figure_height` (in `unit`) set the
size of the whole image: `stokesforge_render_svg::fit_figure_size` scales the
frames in proportion (the axis bands, margins, titles, Fixed reserve and Left /
Top keep their size; in Free the positions and frames scale about the top-left
corner of the frames), width first and the height measured after it. They are
applied **last** in `apply` (the bands depend on everything else in the call,
and the range with them), the fit is checked there: a value outside
`[min, max]` (min rounded up, max rounded down to two decimals) raises
`InvalidValueError` "figure_width must be between X and Y cm" with nothing
written, never clamped. The image is whole points, so the size lands within half
a point. `plot_width` / `plot_height` in the same call as either key are
refused. `graph_size()["width"]` reads the result. API `0.4`.

**`graph_size(graph, *, unit="cm")`** reads one snapshot and the layout the
screen and the exports read (invariant 4); it never writes and does not open
the script group. `width` and `height` are the image, `plot_widths` and
`plot_heights` the plot areas of the grid columns and rows (the ones a graph
from an old file is drawn with), `plot_left` and `plot_top` are `None` for
Auto, otherwise the stored value raised to the smallest the axes allow, and
`fixed_size` a boolean. `layer_placement` is `"grid"` or `"free"` and `layers`
is `[]` on the grid. On a free graph it reports the image size, empty
`plot_widths` and `plot_heights`, `None` for `plot_left` and `plot_top`, and in
`layers` one dict per cell in stacking order: `panel` (`(row, column)`), `left`,
`top` (page coordinates as stored, not subtracted from any origin), `width`,
`height`, in `unit`. Contract:
`tests/set_graph.rs`.

Outside `set_graph` for now (nothing technically prevents them, they
were not judged safe enough for this batch): fonts and anchors of the titles,
colors of the axes and of the legend, mirror axis and tick labels,
top axis, and every series setting (`plot`, `set_group_style`).

The workbook editing batch sends the commands the interface uses
(`InsertRows`, `DeleteRows`, `SetColumnType`, `Move`, `DuplicateWorksheet` or
`InsertCopy`, `SetNoteText`), in the script's undoable group. A column write
by the script (`insert_rows`, `delete_rows`, `set_column_type`)
updates the version it had read of these columns (see "Read
version"): its following writes do not refuse themselves. The calculation
(`update_calculation`, `remove_calculation`) and the transposition are not
exposed.

### Graph themes (#546)

`pyst.apply_theme(graph, theme, *, families=None, add_missing_layers=False)`
applies a named graph theme (the themes of #514) to a graph, and
`pyst.themes()` lists the themes a script can name. A graph made by `pyst.plot`
**still takes no default theme**: the script keeps control, and a theme is
applied only by this call.

- **Writes** like `set_graph` (`themes.rs`): prepare, `begin_write`, prepare again
  under the reservation, then `bridge::set_graph_spec` (frames fixed, ranges
  frozen, #529): one `SetPlotSpec` in the `Script` group, and a theme that
  changes nothing writes nothing. The copy itself is
  `stokesforge_render_svg::themed_spec`, the function the application uses.
  Neither the recent-theme order nor the use counters of the application move.
- **Parts (#635).** Without `families=`, the call applies the **parts the theme
  sets** (Colours, Fonts, Axes, Legend, Curves, Size: `themed_spec_parts`), like
  the Apply Theme window: Light, Dark, Slides and Slides Dark never touch the curves except
  that the automatic curve colours follow the background and the colours a
  previous theme gave return to automatic. With `families=`, exactly the named
  families are copied, as before (the list of names is unchanged). The script
  creates no link to a theme and copies nothing into the file. The signature
  does not change, so `__api_version__` does not move (a behaviour of an
  existing default, not a line of the list).
- **Names.** A built-in by its key (`presentation-dark`) or its name in any
  catalogue language, whatever the interface language (`Slides Dark`,
  `Diapositives sombres`); the catalogue is Work, Light, Dark, Article, Slides and
  Slides Dark (listed in that order), and a removed name (`publication`, `kinetics`...) is an
  unknown theme (#649); a user or project theme by its name. Case and extra
  spaces are ignored. A `builtin:`, `user:` or `project:` prefix restricts the
  source, and the `key` that `themes()` returns is accepted too. A built-in never
  changes (#649): the user's own "Light" is a user theme (a bare name finds it
  before the built-in; `builtin:light` is always the original).
- **Where the library comes from.** The engine holds plain data, never a
  callback (invariant 9): the host calls `ScriptEngine::set_theme_library`
  **before every run** (the engine is reused, the user's themes change between
  runs; `AppState::script_theme_library`). Without it (the command line, the
  script tests) the built-ins are the originals, known by key and English name
  only, and there are no user themes; the families answer to their key, their
  English label and `style` only (see Families). The themes of the project are always read
  from the snapshot: they travel with the `.stf`.
- **Families.** Left out, `families` is that of the default theme of new graphs
  (every family but the texts and the axis ranges). A family is named by its key
  (`title-fonts`), the same with underscores (`title_fonts`) or the name the
  Apply Theme window shows (#551): its English label (`Title fonts`, `Size`),
  everywhere, headless too; the label of every catalogue language (`Courbes`,
  `Polices des titres`) when the application injected them
  (`ThemeLibrary::with_family_names`, plain data, whatever the interface
  language; never the pseudo-locale). `style` (the Style box: Background, Title
  fonts, Axes, Legend, Curves, Color bar) names the six parts, everywhere. Case
  and spaces are ignored, `_` counts as `-`, accents are **not** folded
  (`Legende` is refused); naming a family twice is fine. An empty list or an
  unknown name raises `InvalidValueError` (the message lists the keys and
  `style`). `add_missing_layers` adds
  empty layers up to the theme's count; off by default.
- **Same name in several places (#546 T7).** Never an error. The order is
  project theme, then user theme, then built-in: the first is applied and a
  `UserWarning` (shown in the console, every time) says so, for example
  `Theme 'Fig A': project:Fig A applied, user:Fig A ignored`. A `builtin:`,
  `user:` or `project:` prefix searches one source only and gives no warning
  (one only when several themes of that source match: the first in list order
  wins). The policy is the single function `themes::choose_among`.
- **Errors.** `UnknownThemeError` (a kind of `InvalidValueError`) when no theme
  answers to the name. From the command line, the message for a
  user theme says that user themes exist only in the application.
  `BrokenReferenceError` for a stale handle, `InvalidValueError` for a handle
  that is not a graph.
- `themes()` returns dicts `name`, `key`, `source` (`builtin`, `user`,
  `project`) and `modified` (frozen API, always `False` since #649), built-ins first (Work first), then user, then project.

**Portability, to say in every script that uses a theme.** A theme is not part
of the script. A **user theme** exists on one machine and is unknown to the
command line: the same script gives another result, or fails with
`UnknownThemeError`, elsewhere. A **project theme** travels with the `.stf`. A
**built-in** is the same everywhere (it never changes), but a user theme of the same name wins a bare name on one machine. A robust script draws its own style (`set_graph`, `plot` options) and
uses no theme.

### Series groups (#196)

`pyst.plot([y1, y2, …], x)` creates **one group**, like series added
together from the interface (`PanelSpec::push_series_batch`); a list of a
single column creates none. `x` is `None` (the X column to the left of each `y`
by its role, otherwise the row index), a shared column or a list of the
same length as `y`. `label` is a string for
one series, a list (one name per series) for a batch; `group_name` names the
group (refused for a single series); `x_error`/`y_error` serve only a
single series. Without them, **each** series is paired by role like in the
window (#360): the first column with the role `x_error` / `y_error` to the right
of its `y`, before the next ordinate column; `x_error=None` / `y_error=None`
(explicit, in `**options`: the key is present with the value `None`) disables
the pairing. This changes what `plot` does with the same call, without changing
the list of the API below. Automatic colors follow the palette, series after series (`SeriesSpec::from_palette`, at the series' rank over the whole panel, right Y axis layer included).
`color` follows the same rule as `label` (#207): a list gives one color per series (`InvalidValueError` if its length is not that of the batch); a single string applies to **all** series of the batch; for a gradient, see `apply_gradient`.

| Call | Effect |
|---|---|
| `series(g, *, panel=(0, 0), axis="left")` | list of dictionaries `index`, `name`, `group` (`None` if alone), `color`, `visible`, `y` (handle) |
| `series_groups(g, *, panel, axis)` | list of `id`, `name` (`None` = automatic name), `members` (ranks) |
| `group_series(g, indices, *, name=None, panel, axis)` | new group in place of the first series; returns its number. The series leave their former group, which disappears with its name if it is empty |
| `set_series_group(g, index, group, *, panel, axis)` | joins after the members, or leaves the group with `None`; returns the new rank |
| `rename_group(g, group, name, *, panel, axis)` | `""` restores the automatic name |
| `ungroup(g, group, *, panel, axis)` | dissolves: the series stay, style kept |
| `remove_group(g, group, *, panel, axis)` | removes the group **and its series** |
| `set_group_style(g, group, *, panel, axis, line_style, line_width, symbol, symbol_size)` | sets each given option on all members |
| `apply_gradient(g, group, gradient, *, panel, axis)` | `gradient`: identifier of a provided palette (`blue-red`…), name of a palette saved **in the project**, or list of `#RRGGBB` stops. The group **retains** the stops (a color bar reads them) |
| `color_bar(g, groups=None, *, value_from, row_column, chain, scale, orientation, position, ticks, title, labels, ranges, length, thickness, visible, panel, axis)` | sets the layer's color bar (#499), creating it when there is none; one undo step. `groups`: group numbers (the order of the list does not matter: the bar always follows the graph's order of the groups; a group already on the bar keeps its range and label); `labels`: Typst label of the break after each group, one per group (the last group on the bar has no break); `ranges`: `(from, to)` per group, `None` = automatic; `value_from`: `x_prime` (default), `comments`, `long_name`, `short_name`, `units`; `row_column`: the column read by row series (`None` clears it, leaving it out keeps it); `scale`: `linear` or `log`; `orientation`: `horizontal` or `vertical` (forced by the places below / right); `position` (also drops a dragged place): `top_left`, `top_right`, `bottom_left`, `bottom_right`, `below`, `right`; `ticks`: `breaks` or `auto`; `length`, `thickness`: size of the strip in points, bounded (4 to 4000; at least 20 for the length), the length applying to a bar inside the frame only (below / right it follows the frame); a left-out value keeps the current one, and a script cannot go back to the automatic size; `visible` keeps its current value when left out (a new bar is shown); `visible=False` hides the bar and gives the curves their own colors back. A group put on the bar without a retained gradient gets the first provided palette. An unknown key, an unknown group or a `labels` / `ranges` list of the wrong length is refused (`InvalidValueError`) and changes nothing |

#### `axis` and the right Y axis layer (#769)

A right Y axis is a layer of its own in the panel, with its own series, groups,
graphic objects and color bar. `axis="right"` names the first such layer of the
`panel=` cell: its ranks and group numbers are those of that layer.
`plot`, `set_graph` (for a Y key) and `add_shape` create it when it is missing;
the other functions read it and raise `InvalidValueError` when there is none. A
panel that already holds four axis layers and no right Y axis layer refuses the
creation, and nothing is written. Without `axis` every function reads the
panel's own layer: `series(g)` does not list the right curves (it did before
#769), use `series(g, axis="right")`.

A group number is the spec's: stable as long as the group exists. The
gestures replay those of the interface (`PanelSpec::group_series`,
`set_series_group`, `dissolve_group`, `remove_group`, `apply_group_gradient`);
groups stay contiguous. Palettes saved at user level (outside the project) are
not visible to a script, which stays reproducible. All these writes are
`SetPlotSpec` commands of the `Script` group (pattern of `add_shape`: validation
before and after reservation). Contract:
`tests/graphs.rs` (groups in one call, reading, gestures and undo with a single
`undo`, refusal without mutation, stale handles).

### Running a script file (#552)

`ScriptEngine::run_file(path)` runs a Python file in the script runner
like `python file.py`. The file is read **on the engine thread** of the host, never by the
caller (its bytes travel in the `run` message), and compiled from its **bytes** (byte order mark, CRLF, an encoding
declaration and `from __future__` are Python's own business) under its real,
absolute name, so the traceback of the file and of every helper shows path and
line. An unreadable file is `ScriptError::ReadFile { path, source }` (a host
error, not a script error).

While it runs:

- the namespace is **fresh** and discarded at the end: the console's variables
  do not move and do not see it, and its variables are not seen by the console.
  `__name__ == "__main__"`, `__file__` is absolute, `sys.argv == [path]` and
  `sys.modules["__main__"].__dict__` is that namespace (dataclasses and pickle
  work);
- the **folder of the chosen path** is first in `sys.path` (a symbolic link is
  not resolved, no `\\?\` form is built); the interpreter's own search
  paths stay as they are (isolated mode). The working directory does
  not change: relative paths keep meaning the process folder, and a script
  uses `Path(__file__).parent`;
- `sys.dont_write_bytecode` is set: no `__pycache__` appears next to the
  user's files.

After the run, whatever its end (success, error, Stop), `sys.path` (same list
object), `sys.argv`, `sys.modules["__main__"]` and `sys.dont_write_bytecode`
are as before, and the modules imported from the script's folder are removed
from `sys.modules` (those whose file or `__path__` is under the folder, **not**
under the interpreter's prefix (`sys.prefix` and its relatives), and not native extensions with their packages). An
edited helper is therefore read again at the next run, and a new sibling is
found. The set-up (`python/pyst/_files.py`, in the runner) happens **before**
`running` becomes true and the restoration **after** it dropped and the pending
asynchronous exception was cleared: otherwise Stop could fire inside
`importlib` (see "Interruption, in two halves").

A file run is **its own run** for the read versions (#312): what the console
read does not protect it, and what it read does not protect the next run; the
console's table is put back at the end. One run is one `Script` group, so one
undo.

`exit()` and `exit(0)` (`SystemExit` with no code or 0) are a **normal end**,
the writes are committed. Any other code (`exit(2)`, `exit("message")`) is an
error: the group is rolled back like after any uncaught exception. The rule
is the same for console text and for files.

**From the window (#552).** File ▸ Run Script File…, the console's **Run File…**
(both open the picker, `.py` and `.pyst`) and the confirmed drop of a script
call `run_file`; **Run Again** reruns the last file of the session (kept in
`AppState`, never in the project or the preferences). The output, the status
messages, the single undo step and Stop are those of a console run, and the
console text is left alone. Opening a project never runs a script.

**Stop reaches the first run (#552).** `AppState` holds the engine in a shared
slot that the detached run thread fills the moment the engine exists (it used
to be stored only when the first run ended, so Stop did nothing then). A Stop
clicked before the script has entered Python (Python still starting) is kept
as a pending request, applied by `poll_script` as soon as the engine is
running, and cleared at the start and at the end of every run: it never leaks
into the next run.

Limits, stated in the manual:

- `pyst` is refused in a thread the script creates (only the main thread of the
  runner talks on the channel);
- the output comes at the end of the run only, never streamed;
- `multiprocessing` does not work;
- `input()` is unsupported (there is no terminal to read from);
- there is no `pip`: only the packages of the default environment (numpy, scipy);
  a PEP 723 block in a script file is ignored;
- run only scripts you trust: a script is a program with the user's rights.

Contract:
`stokesforge-script/tests/script_files.rs`, `stokesforge-cli/tests/run.rs`.

### CLI without a window (#71)

```sh
stokesforge-cli run --out resultat.stf calcul.pyst
stokesforge-cli run --project resultat.stf --out suite.stf suite.pyst
```

`run` starts the script runner like the application does: the interpreter named
by `STOKESFORGE_SCRIPT_PYTHON` if set, else the default uv environment (prepared
on first use, `uv` found like for extensions). Without `--project`, the script receives an empty project; without `--out`,
there is no final save. The Python file is run by `ScriptEngine::run_file`
(next section), so its folder is importable. stdout and stderr
are preserved; an exception prints its full trace and returns a non-zero
code. `--out` is written only after success. Scripts go through the
same `ScriptEngine`, actor and commands as the console.

`scripts/cli-dist.sh` builds the Linux package `dist/stokesforge-cli/`. It
carries `uv` and `python-dist/` (the base set, below) next to the executable, and
its checks run in an emptied environment with the network cut and no interpreter
named: the default environment is built offline from the package.

### Navigation and metadata

`children` follows folders, workbooks, then sheets; a column, a graph
or a note returns an empty list. A returned list does not update
by itself. Each call reads a single snapshot of the project, and every
returned handle keeps the epoch of that snapshot.

`info` always returns the following five keys:

| Key | Value |
|---|---|
| `name` | short name of the node, or project name for its root |
| `kind` | `folder`, `workbook`, `worksheet`, `column`, `graph`, `note`, `script_settings` or `unknown` |
| `parent` | handle of the parent; `None` at the root |
| `row_count` | length of a column; maximum of the lengths for a sheet (zero if empty); `None` elsewhere |
| `column` | dictionary below for a column; `None` elsewhere |

`values` and `set_values` of a `datetime` column stay numbers (POSIX timestamps, seconds): only the grid displays and reads dates (#218).

The `column` metadata carry `type` (`numeric`, `datetime`, `mixed`),
`role` (`x`, `y`, `x2`, `y2`, `x3`, `y3`, `x4`, `y4`, `z`, `x_error`, `y_error`, `label`, `none`), `long_name`,
`unit`, `comment`, `x_prime` (number or `None`, #164, read-only), `display_format`,
`formula` (column letters, `#REF` for a read column that has disappeared, or `None`) and `version`
(modification counter). Modifying this dictionary never touches the
model. Read `info` again after a modification to get the current state.

```python
for objet in pyst.children():
    print(pyst.info(objet)["name"], pyst.info(objet)["kind"])

feuille = pyst.resolve("[Book1]Sheet1")
for colonne in pyst.children(feuille):
    description = pyst.info(colonne)
    print(description["name"], description["column"]["unit"],
          description["row_count"])
```

### Text and mixed cells

The current model no longer has a homogeneous `Text` type: a text column
is a `mixed` column containing text cells. `values` preserves the
stored type of each cell: a text `"12.5"` stays a string, an empty cell
becomes `None`, an empty string stays `""`, and a NaN number stays a
`float` NaN. Dates stay POSIX timestamps in seconds.

```python
cellules = pyst.values(pyst.resolve("[Book1]Sheet1!Etiquette"))
# Exemple : ("échantillon A", None, "", "12.5")

import numpy as np
numerique = pyst.column(pyst.resolve("[Book1]Sheet1!A"))  # copie en lecture seule
mixte = np.array(cellules, dtype=object)                # copie explicite
```

`values` copies in time and memory proportional to the number of cells,
including for a numeric column; its tuple is an immutable snapshot.
`column` keeps its numeric contract (a read-only copy, bit for bit) and refuses a mixed
column with `InvalidValueError`. Reads change neither the revision nor
the history. A target other than a column makes `values` fail with
`InvalidValueError`; any deleted handle, or one from a reloaded project, is
refused with `BrokenReferenceError`, before looking at its kind.

`pyst.import_file("spectre.csv", recipe="My Jasco")` (a template you saved) accepts a
text path or `pathlib.Path` and returns the list of handles of the sheets
created. Without a template name, it applies the automatic choice, otherwise the
permissive recipe. It respects the template settings (ignored columns, types,
metadata, blocks and split into sheets) and always creates a new
workbook; the modes that modify an active sheet concern the wizard.
An Origin project (`.opj` or `.opju`) is read too: one workbook per Origin book and one
sheet per `Data` sheet (every sheet with columns when a book has none named
`Data`), columns carrying their long names, units, roles and the Horiba
information; a template name with an `.opj` or `.opju` is refused. An `.opju` read only
in part (`OriginProject::partial`) is imported without a word from `pyst` (the API is frozen:
no warning channel); `stokesforge-cli import` prints a warning line, the application an
orange one.
A single `pyst.undo()` or Ctrl+Z removes the whole import. The sheet it creates
is named after the file and carries no "Raw Data" mark (#488: only the
application's **One Workbook per File** marks its sheet). A script that writes
the value of an imported column of a still-marked "Raw Data" sheet renames it
"Sheet1" inside its group, like the interface, so a path such as
`[x]Raw Data!A` stops resolving after the write and `[x]Sheet1!A` takes over; a
script resolves the name again after a write. An unknown template or an
unreadable file raises `InvalidValueError` before any mutation; an error
during creation aborts the macro. Parsing and commands run on the
host, like the other calls to the model.

A handle (`Handle`) is **opaque**: no Python constructor, no exposed integer;
resolution, navigation, creations and import produce them. It stays
valid after a rename, a move, and even after a deletion
**followed by an undo** — this is
the identity contract, ensured by the model (monotonic identifiers, never
reused). It is invalidated by a `Load` or a `NewProject`, detected through the `epoch` of
the snapshot even before looking up the `NodeId` in the current tree
([`session.md`](session.md)).

Four exceptions, and only four: `UnknownPathError`,
`BrokenReferenceError`, `InvalidValueError`, `ConcurrentWriteError`. The first
three come as is from the v1 specification, to avoid renaming
them later; the fourth distinguishes the immediate refusal of a write whose column has
changed since it was read (#312, without retry) from the other refusals.
Every host error — `SessionError`, `CommandError`, `CoreError` — is
**translated** into one of them, never carried as is through the
channel.

## Frozen API V1 (#331)

This is the **reference list** of the `pyst` surface: names,
signatures, exceptions, option keys, keys of the returned dictionaries
and their enumerated values. The API is **alpha** (`0.x`, see "API version"
below): the list is guarded, but no promise is made that a script keeps
working until API `1.0`. The tables of the neighboring sections **comment on** it (effects,
examples) but do not replace it. Docstrings and error messages stay
outside the list (S8: both in English; docstrings since #376).

**Change rule.** Any change to this list — call, parameter,
default, exception, option key, key or value of a return — is an **explicit
decision** (issue or user request), made **in the same commit**
as the code: the relevant block is updated here, and only then the code.
An addition is an evolution of the API, not a detail; a removal or a rename
breaks scripts. The test `crates/stokesforge-script/tests/frozen_api.rs`
reads the blocks below (it keeps no copy of them) and fails on any
difference with the module actually built, saying which one.

### API version (#356)

`pyst.__api_version__` is a string `"MAJOR.MINOR"`, the constant
`PYST_API_VERSION` of `stokesforge-script/src/host/ops/surface.rs` (currently `"0.25"`).
It is independent of the software version.

- **Alpha, `0.x`**: any change of the list (addition or break) raises the minor
  (`0.4` to `0.5`); there is no stability promise. `1.0` stabilizes the API.
- **From `1.0`**: a pure addition raises the minor; any modified or removed line
  (adding an optional parameter changes the signature line) raises the major
  and resets the minor to 0. The API major may not exceed the major of the crates.
- **Snapshot**: each version has a frozen copy of the list,
  `crates/stokesforge-script/tests/api-witnesses/vX.Y.txt` (one line
  `<kind> <name><TAB><entry>` per entry, sorted with `LC_ALL=C`; print it with
  `scripts/versions-aligned.sh --pyst-snapshot`). A surface change brings, in
  the same commit, the doc update, the new constant and the new snapshot.
- **Chain of checks**: the built module equals the doc (`frozen_api.rs`, which
  also checks `__api_version__` against the constant); the doc equals the
  snapshot of the constant's version, and the version follows the previous
  snapshot and the rules above, with no bump without a change
  (`scripts/versions-aligned.sh`, `fmt` job); the snapshot of a version already
  in a tag `v*` is identical to its content at that tag (the job fetches the tags).

Format (read by the test): one ```` ```pyst-api <genre> <nom> ```` block per
list, one entry per line.

- `module <nom>`: `function nom(signature)` (the signature is the one
  `inspect.signature` returns, default values included; the stubs are real
  Python, so the defaults are the real ones), `class nom`,
  `exception nom` or `module nom` (submodule). Names that start with `_`
  are not public and are not listed.
- `options <appel>`: the keys accepted by `**options` / `**metadata`. For
  `set_graph`, the list is the constant `SET_GRAPH_OPTIONS`
  (`stokesforge-script/src/set_graph.rs`); for `plot`, `PLOT_OPTIONS`
  (`graph.rs`); for `set_column_meta`, `COLUMN_META_FIELDS` (`surface.rs`).
  The "unknown key" message of each one lists them, and the test compares this
  message to this block.
- `returns <nom>`: the keys of the returned dictionary (the order is not fixed).
- `enum <nom>`: the enumerated values, as input (accepted) and/or as output
  (returned). Any other value is refused with `InvalidValueError`, except the
  `model` of `fit`, where an unknown text is read as a formula.

### Module `pyst`

```pyst-api module pyst
exception BrokenReferenceError
exception ConcurrentWriteError
class Handle
exception InvalidValueError
exception UnknownPathError
exception UnknownThemeError
function add_shape(graph, kind, x1, y1, x2, y2, *, panel=(0, 0), axis='left', line_color='', line_width=1.5, fill_color='')
module analysis
function apply_gradient(graph, group, gradient, *, panel=(0, 0), axis='left')
function apply_theme(graph, theme, *, families=None, add_missing_layers=False)
function children(handle=None)
function color_bar(graph, groups=None, *, value_from=None, row_column=Ellipsis, chain=None, scale=None, orientation=None, position=None, ticks=None, title=None, labels=None, ranges=None, length=None, thickness=None, visible=None, panel=(0, 0), axis='left')
function column(handle)
function create_column(worksheet, name=None, column_type='numeric')
function create_workbook(name=None, parent=None)
function create_worksheet(workbook, name=None)
function delete_rows(worksheet, at, count=1)
function duplicate(handle, name=None)
function export_graph(graph, path, *, png_scale=4.0)
function graph_size(graph, *, unit='cm')
function group_series(graph, indices, *, name=None, panel=(0, 0), axis='left')
function import_file(path, recipe=None)
function info(handle)
function insert_rows(worksheet, at, count=1)
function move(handle, parent, index=None)
function plot(y, x=None, *, graph=None, name=None, parent=None, **options)
function redo()
function remove(handle)
function remove_group(graph, group, *, panel=(0, 0), axis='left')
function remove_shape(graph, index, *, panel=(0, 0), axis='left')
function rename(handle, name)
function rename_group(graph, group, name, *, panel=(0, 0), axis='left')
function resolve(path)
function root()
function save()
function save_as(path)
function series(graph, *, panel=(0, 0), axis='left')
function series_groups(graph, *, panel=(0, 0), axis='left')
function set_column(handle, values, *, expected_version=None)
function set_column_meta(handle, **metadata)
function set_column_type(column, column_type)
function set_graph(graph, *, panel=(0, 0), axis='left', unit='cm', **options)
function set_group_style(graph, group, *, panel=(0, 0), axis='left', line_style=None, line_width=None, symbol=None, symbol_size=None)
function set_note(note, text)
function set_series_group(graph, index, group, *, panel=(0, 0), axis='left')
function set_settings(target, values)
function settings(target)
function set_values(handle, values, *, expected_version=None)
function themes()
function transpose_rows(worksheet, rows)
function undo()
function ungroup(graph, group, *, panel=(0, 0), axis='left')
function values(handle)
```

A `Handle` has no public attribute or method (no constructor, no exposed
integer): `dir(pyst.Handle)` without the `_` names is empty. `UnknownThemeError` derives from
`InvalidValueError`, the other four exceptions from `Exception`.

### Module `pyst.analysis`

```pyst-api module pyst.analysis
function baseline(y, x=None, *, method='anchors', points=None, zones=None, degree=1, interpolation='segments', op='subtract', keep_baseline=False, keep_results=False, auto_recalc=True, replace_original=False)
function combination(y, references, x=None, reference_x=None, *, non_negative=False, fit_range=None, residuals=False, reference_columns=False, sigma=None, keep_results=False, auto_recalc=True)
function correct(y, reference, x=None, reference_x=None, *, op='divide', keep_results=False, auto_recalc=True, replace_original=False)
function deconvolve(y, response, x=None, response_x=None, *, method='richardson-lucy', iterations=50, noise=None, shift=0.0, subtract_response_floor=True, response_rise=None, keep_results=False, auto_recalc=False)
function fit(y, x=None, *, model='linear', degree=3, initial=None, bounds=None, fixed=None, shared=None, fit_range=None, residuals=False, sigma=None, keep_results=False, auto_recalc=True)
function integrate(y, x=None, *, ranges=None, under='zero', cumulative=False, normalize=False, keep_results=False, auto_recalc=True)
function peaks(y, x=None, *, shape='gaussian', background='constant', centers=None, link_widths=False, center_window=None, prominence=0.05, max_peaks=6, fit_range=None, residuals=False, peak_columns=True, sum_column=True, keep_results=False, auto_recalc=True)
function readiness(kind, **options)
function reconvolve(y, response, x=None, response_x=None, *, components=1, shift=0.0, fit_shift=True, window=None, background='before_rise', rise=None, subtract_response_floor=True, response_rise=None, residuals=False, keep_results=False, auto_recalc=False)
function smooth(y, x=None, *, method='adjacent', window=5.0, window_unit='points', order=2, keep_results=False, auto_recalc=True, replace_original=False)
```

### Option keys

```pyst-api options plot
plot_type
color
line_style
line_width
symbol
symbol_size
label
group_name
title
x_title
y_title
x_scale
y_scale
x_scale_offset
y_scale_offset
x_from
x_to
y_from
y_to
axis
x_error
y_error
histogram_bins
symbol_every
```

```pyst-api options set_graph
title
title_visible
title_color
text_color
axes_color
background
stale_warning
decimal_comma
text_font
text_scale
panel_title
x_title
y_title
x_scale
y_scale
x_scale_offset
y_scale_offset
x_from
x_to
y_from
y_to
x_auto_range
y_auto_range
x_inverted
y_inverted
x_grid
y_grid
x_reference_lines
y_reference_lines
x_tick_label_factor
y_tick_label_factor
x_tick_label_digits
y_tick_label_digits
x_tick_label_notation
y_tick_label_notation
x_top_unit
x_top_title
x_visible
y_visible
legend_curves
legend_visible
legend_position
legend_text_from
legend_template
legend_frame
legend_frame_color
legend_frame_width
legend_background
legend_columns
legend_row_gap
legend_column_gap
legend_swatch_length
plot_width
plot_height
plot_left
plot_top
fixed_size
figure_width
figure_height
layer_placement
layer_left
layer_top
```

```pyst-api options set_column_meta
role
long_name
unit
comment
display_format
formula
keep_data
```

### Return shapes

```pyst-api returns info
name
kind
parent
row_count
column
```

```pyst-api returns info.column
type
role
long_name
unit
comment
x_prime
display_format
formula
version
```

```pyst-api returns graph_size
width
height
plot_widths
plot_heights
plot_left
plot_top
fixed_size
layer_placement
layers
```

```pyst-api returns graph_size.layer
panel
left
top
width
height
```

```pyst-api returns series.item
index
name
group
color
visible
y
```

```pyst-api returns transpose_rows
sheet
x
columns
```

```pyst-api returns themes.item
name
key
source
modified
```

```pyst-api returns series_groups.item
id
name
members
```

A `pyst.analysis` calculation returns `{columns, values, errors, warnings}`; for
a list of `y`, `{series: [ce dictionnaire, …]}`. The keys of `values`
(`"area.total"`, `"param.tau"`…) are those of the calculation crate, outside this
list. The keys of `columns` below are frozen for the three operations
that always write the same columns.

```pyst-api returns analysis
columns
values
errors
warnings
```

```pyst-api returns analysis.batch
series
```

```pyst-api returns analysis.baseline.columns
corrected
baseline
```

```pyst-api returns analysis.correct.columns
corrected
```

```pyst-api returns analysis.smooth.columns
smoothed
```

```pyst-api returns readiness
ready
reason
message
```

`readiness` adds `needed` and `have` when `reason` is `needs_points`.

```pyst-api returns readiness.needs_points
ready
reason
message
needed
have
```

### Enumerated values

```pyst-api enum kind
folder
workbook
worksheet
column
graph
note
script_settings
unknown
```

```pyst-api enum type
numeric
datetime
mixed
```

```pyst-api enum column_type
numeric
datetime
mixed
```

```pyst-api enum role
x
y
x2
y2
x3
y3
x4
y4
z
x_error
y_error
label
none
```

```pyst-api enum plot_type
line
scatter
line_scatter
bar
histogram
error_bar
```

```pyst-api enum line_style
none
solid
dash
dot
dash_dot
```

```pyst-api enum reference_line_style
solid
dash
dot
```

```pyst-api enum symbol
none
circle
square
triangle
diamond
plus
cross
```

```pyst-api enum scale
linear
log
```

```pyst-api enum axis_scale
linear
log
log10
ln
log2
reciprocal
offset_reciprocal
probability
probit
logit
```

```pyst-api enum length_unit
cm
mm
pt
in
```

```pyst-api enum layer_placement
grid
free
```

```pyst-api enum axis
left
right
```

```pyst-api enum legend_position
top_left
top_right
bottom_left
bottom_right
```

```pyst-api enum legend_text_from
long_name
comments
x_prime
units
short_name
long_name_units
long_name_comments
custom
```

```pyst-api enum theme_family
background
texts
title-fonts
axes
axis-ranges
size-and-page
legend
curves
color-bar
```

```pyst-api enum theme_source
builtin
user
project
```

```pyst-api enum shape_kind
rectangle
ellipse
line
arrow
```

```pyst-api enum export_extension
svg
pdf
png
```

```pyst-api enum analysis_kind
baseline
correct
smooth
integrate
fit
peaks
reconvolve
deconvolve
combination
```

```pyst-api enum readiness_reason
needs_points
needs_zone
bad_expression
no_parameter
invalid
```

```pyst-api enum baseline_method
constant
anchors
line
zones
```

```pyst-api enum baseline_op
subtract
divide
```

```pyst-api enum integrate_under
zero
line
```

```pyst-api enum smooth_method
adjacent
savitzky-golay
median
```

```pyst-api enum fit_model
linear
polynomial
exponential
exponential_offset
exponential2
logarithm
power
gaussian
lorentzian
```

## No Python in the application process — the part the build holds

The rules and the guard are in [`invariants.md`](invariants.md) (invariant 9):
the application and its crates link no CPython, no PyO3 and no numpy; an
architecture test refuses them in the workspace resolution. Their trace in the
code: `bridge.rs` and the other operation files name no Python type at all;
`host/dispatch.rs` decodes the JSON of a `call` and calls them, and the answer
goes back as a `reply`. The old compile-time `Ungil` check (no GIL-bound value
across a wait on the actor) became moot: nothing there can hold a GIL.

Path resolution is no longer rewritten in the bridge: `stokesforge-core` exposes
`Tree::resolve`, the repository's only implementation of the `[Book1]Sheet1!ColA`
grammar, and the bridge calls it on the tree of its snapshot. A path name is
case-sensitive; the exact name wins, and only if no node has it, an uppercase `T`
reads as the transpose mark `ᵀ` (#494: `[Book1]Sheet1T` finds `Sheet1ᵀ`, `Sheet1t`
does not), for folders, workbooks and sheets alike.

## Output capture

Inside the runner, `sys.stdout` and `sys.stderr` are replaced **once** by relay
objects. While the main thread runs a script they write to a per-run buffer
(returned in `done`, so the output still arrives **at the end of the run**, not
streamed); any other write (another thread, no run) goes to the real stream.
At the file-descriptor level, the runner moves its channel to private
non-inheritable descriptors **before importing anything else**, points fd 0 at
the null device and fd 1 at fd 2: a C `printf` or `os.write(1, …)` lands in the
process's error output (`script.log`, or the terminal for `stokesforge-cli run`)
and can never corrupt a frame. `SystemExit` follows the rule above (`exit()` and
`exit(0)` commit; any other code rolls back).

## Extensions: a Python file in its own process (#616)

A `pyst` script runs in the **script runner**, a separate process under
[`ScriptEngine`](#two-flags-and-one-thread). An **extension** is also a Python
file that StokesForge runs in a separate process, so that a crash, an endless
loop or a memory blow-up costs that process and never the user's project. The
process is a **pure-Python child** (below) run by a Python that StokesForge's
own `uv` installed (the one place that starts a process is
`stokesforge-extensions::launch::start`). It is **not** `pyst`: `import pyst`
fails there (`ModuleNotFoundError`), no session exists in the child, and a
tool never sees a node of the project. Since #639 the console and the script
files run in the same kind of process (the script runner, above), prepared by the
same uv, with `pyst` as a client; the two differ in what the child imports and
in whether a session exists on the host side.

Crates and files:

- `stokesforge-extensions` (no Python, no UI): the framed protocol, the host
  (reader thread, writer thread, mailbox, status), the Python child and the
  environment code (`python`, `environment`), the Rust half of a child
  (`child`, used by the fake child of the tests only), and the session client
  that turns a result into one `apply_extension_write`
  ([`session.md`](session.md#an-extensions-write-616)).
- `stokesforge-extensions/python/stokesforge_extension/`: the pure-Python
  package an extension imports (`@tool`, `Result`, the panel widgets). Its
  docstring is the author's documentation: one function per tool, receiving the
  settings and the columns, returning values, no hidden state (the host may
  restart the process between two gestures).

### Which Python an extension runs in (#638, a trial)

Extensions run **only** in a Python installed and managed by StokesForge's own
`uv`: never a system Python, never a program found through `PATH`, never an
interpreter the user picked.

1. **uv** is found by `environment::find_uv`, never through `PATH`: the variable
   `STOKESFORGE_UV` (an absolute path; development and tests), then `uv[.exe]`
   next to the executable (the packages, #641), then, in a build made from this
   repository, `vendor/uv/uv[.exe]` (a path fixed at compile time, used if the
   file exists). `scripts/uv-vendor.sh` downloads the release pinned in
   `vendor/uv/lock.env` (version and sha256 per platform) into `vendor/uv/`,
   ignored by git; run it once per checkout (a worktree needs its own run;
   `scripts/try.sh` runs it itself when the checkout has none).
2. **What the extension needs** is its PEP 723 `# /// script` block
   (`requires-python`, `dependencies`), read with the anchoring of PEP 723's
   reference (a whole line opens the block, the last `# ///` of the run of
   comment lines closes it; two blocks or an unclosed one are errors, the TOML
   is checked). No block: `requires-python = ">=3.12"`, numpy and scipy. A block
   without numpy gets numpy added: the child imports it.
3. **A proxy script** holding only the merged block is written under
   `<data>/python/runtime/envs/env-<hash of the block>.py`, so nothing is ever
   written next to the extension and one environment serves every extension
   with the same dependencies. uv then runs twice, with `--no-config`,
   `--managed-python`, `UV_CACHE_DIR=<data>/python/cache`,
   `UV_PYTHON_INSTALL_DIR=<data>/python/install`, `UV_PYTHON_INSTALL_BIN=0` (no
   shims in `~/.local/bin`) and every other `UV_*` and `PYTHON*` variable
   removed: `uv sync --script <proxy>` (builds or reuses the environment;
   downloads Python and the packages on first use) and `uv python find --script
   <proxy>` (prints the interpreter). The child is then started on that
   interpreter by `Launcher::python_child`: `uv run` is not used, because it
   would keep Python as a child of uv, out of reach of the death-with-the-host
   guarantee, and uv's output would share the channel.
4. `<data>/python` is `stokesforge_import::config_dir::python_dir()`:
   `<STOKESFORGE_CONFIG_DIR>/python`, else `python/` in the system data folder
   (`$XDG_DATA_HOME/stokesforge`, `~/.local/share/stokesforge/python` on
   Linux). Never the home root.
5. **Starting does not block.** `UvStarter::start` returns at once with the
   status `Preparing` (`Host::start_deferred`; `Starting` follows once the
   environment is ready and the child is launched, then `Ready` at its hello;
   the panel keeps saying "Starting…" until a poll has read the panel the hello
   declared, so "Ready" never shows over the file's name, #691);
   the preparation runs on a thread of its own and can take minutes on first
   use. Any failure (no uv, no network, an unknown package, a broken block)
   ends the host as `SetupFailed(SetupFailure::Packages)`, with the reason and
   uv's own output in the log of the extension; a child that dies later is
   `Crashed`. The panel says "Preparing Python…", then for a setup failure
   "The Python packages could not be installed" (red, with Open Log), and
   "The extension stopped" for a crash (#641). The console's first run reads
   "Preparing Python…" in the status bar until Python is ready, then
   "Running script…"; its failure sentence is the same one.
   **User-picked interpreter (#641).** The preferences keep
   an optional absolute interpreter per extension file
   (`extension_interpreters`, keyed like `confirmed_extensions`; set, reset and
   read through `AppState::{set,reset,}_extension_interpreter`). Such a start
   (`ProcessStarter::start_with_interpreter`) runs no uv and ignores the
   PEP 723 block (the user manages the packages): `check_interpreter` runs the
   interpreter once (`-I`, Python 3.11 or later, numpy importable), a failure is
   `SetupFailure::Interpreter` ("This Python cannot run extensions: it needs
   Python 3.11 or later with numpy", detail in the log), then
   `Launcher::python_child` as usual. Never `PATH`; a relative path is refused.
   The confirmation question of the first open adds "It installs: <packages>"
   when the file's block declares dependencies.
   A second open of the same extension rebuilds nothing (uv's cache: the log
   says `Using script environment`).

   **The Python tab (#641).** Preferences ▸ Python, also opened by
   Extensions ▸ Python Environments… (`Action::OpenPythonEnvironments`, which
   opens Preferences and moves `AppState::python_tab_requests`), lists one row
   per known extension: the confirmed ones, the open ones, the ones with a
   picked interpreter and the files of the extensions folder that have an
   environment (`state/python_environments.rs`). Each row says its Python
   (`StokesForge Python 3.12` for the default environments, the version of the
   built environment read from its `pyvenv.cfg`, or the picked path), its
   packages (the merged block, `numpy, scipy` for the default, "Managed by you"
   for a picked Python) and the room its environment takes ("—" for the shared
   default). Choose… (`PickRequest::ChoosePythonInterpreter`) runs
   `check_interpreter` on a thread; a refusal is the lot-A sentence on the row,
   success is saved through `set_extension_interpreter`; Reset forgets it.
   Everything runs on a thread whose reply `poll_python_environments` collects
   in the server tick; the folders sit in `PythonFolders`, so the tests use a
   temporary data folder and a fake uv.
   The logic is `stokesforge-extensions::inventory`: an environment id is the
   stem of its proxy script (`env-<hash>`) and the start of its folder name in
   `cache/environments-v2`, so sizes and deletions need no uv. **Remove
   Unused** deletes the environments that are neither a default one (console,
   CLI, file without a block) nor used by a known file that exists (an open
   extension's file is known), then empties the **download buckets** of uv's
   cache (`inventory::prune_download_cache`, #650): `wheels-*`, `sdists-*`,
   `built-wheels-*`, `builds-*`, `git-*`, `python-*`, then the unpacked
   `archive-*` one by one, last. It is **not** `uv cache prune`, which also
   deletes every cached environment (`environments-*`): the default one, the
   console's, the open extensions'. On Windows a running `python.exe` holds some
   of their files, so the prune stopped halfway and left a hollow default
   environment (the packages "could not be installed" until the next start).
   The environments, `interpreter-*`, `simple-*` and uv's own files are never
   touched; the files of an environment are hard links to `archive-*`, so
   dropping an archive does not break it. The clean-up takes uv's own lock
   (`cache/.lock`) without waiting (a uv that is building makes it skip), goes
   on after an error and only notes in the log what it left (a file a running
   Python holds open); the list of buckets is that of the pinned uv, to check
   at every uv update. **The figures (#659)** count what the disk really gets
   back, by file identity (device and inode on Unix; volume serial and file
   index through `GetFileInformationByHandle` on Windows; never the path),
   because uv builds environments from hard links to `archive-*`: a file is
   freed when its **last link** goes, i.e. when the links the walk found
   (under the folders removed and the buckets emptied) equal the link count of
   the file system; a link from a kept environment or from anywhere else keeps
   it, and a file linked twice counts once. `Removal::freed` (the « N MB
   freed » line) measures before deleting, then, after the prune, drops every
   file that still has a path on disk (the archives left because uv holds the
   lock, a locked file on Windows, a folder that would not go). The **Space**
   column is `inventory::space_report`: for each environment, what removing it
   **alone** would free, counting its links into the download buckets as freed
   (Remove Unused empties them) but a file also linked from another
   environment, listed or not, as kept: an environment sharing most of its
   files with another shows few MB, by design. The **Unused** line is the same
   computation over the unused environments together plus the bucket-only
   files, so it equals the click's figure when nothing changed in between (0
   when nothing is unused). No sampling or cap: the scan walks every file, so
   its time follows the size of the cache; an unreadable file counts 0. On a
   platform with neither Unix nor Windows ids, every path counts as its own
   file. It asks nothing: the environments are derived data, set up
   again when an extension needs them, and the line above the button says what
   goes. **The 30-day rule:** `environments.json` in the Python data folder
   records, per environment id, the extension files that used it and when each
   was last seen present; it is written when an extension starts
   (`UvStarter::prepare`) and by the startup sweep (`state.start_python_sweep()`
   in `main.rs`, on a thread). The sweep marks the present files seen, then
   removes the environments whose every recorded file has been absent for
   30 days or more (29 keeps it; a file seen again starts the count over). A
   file never seen present has no record and is only removed by Remove Unused.

6. **The base set and the offline order (#641).** Every package carries, next
   to `stokesforge-app`, the pinned `uv[.exe]` and a `python-dist/` folder: the
   Python (a python-build-standalone `install_only_stripped` archive under
   `python/<release>/`), the numpy and scipy wheels under `wheels/`, and
   `python-version`. One lock, `vendor/uv/lock.env` (`PYTHON_VERSION`,
   `PBS_RELEASE`, the sha256 and URL of each file): the **default environment
   and the test interpreter are the same** Python patch version and the same
   numpy and scipy (`scripts/python-dist-vendor.sh` refuses a wheel that differs
   from the pins of `vendor/uv/test-requirements.txt`, which `scripts/python-env.sh`
   installs). `find_python_dist` looks like `find_uv`: `STOKESFORGE_PYTHON_DIST`,
   then `python-dist/` next to the executable, then `vendor/uv/python-dist/` of
   the repository (fetched, ignored by git, by `scripts/python-dist-vendor.sh`,
   which `scripts/python-env.sh`, `scripts/try.sh` and the dist scripts run).
   When it is found, **every build tries the base set first**, three uv calls:
   `python install --managed-python <version>` with `UV_PYTHON_INSTALL_MIRROR`
   pointed at `file://<python-dist>/python` (uv reads the shipped archive; a no-op
   once installed), `sync --offline --no-index --find-links <python-dist>/wheels
   --script <proxy>` (the shipped wheels are the only source) and `python find`.
   A block the base set cannot satisfy (another package, a newer Python) makes
   that attempt fail; the log says `the shipped Python and packages are not
   enough (...); using the network`, and the build runs as before with the
   network (a package from an extension's block needs the network once). The
   offline attempt is also what a default environment gets, and the **default
   block pins what ships** (`requires-python = "==<python-version>"`, `numpy==`
   and `scipy==` the versions of the wheel file names): an environment an online
   run built earlier (a newer Python or numpy) has another proxy hash and is
   never reused, so numpy and scipy are the shipped versions, not the latest.
   Without a python-dist folder the default stays unpinned; an extension's own
   block is never pinned. A Windows folder with a space or an
   accent is percent-encoded by `file_url`.
7. **uv dies with the preparation's owner (#641).** uv is started through
   `launch::spawn_tied` (Linux: `PR_SET_PDEATHSIG` from the spawner thread;
   Windows: the job object with kill-on-close, like the Python child) and polled;
   `Host::stop` raises the `Cancel` flag of a deferred start, so closing the panel
   of an extension during its first build kills uv within a few tens of
   milliseconds, and quitting the application (`Drop` of the host, or the death
   of the process) does too. The host is then `Stopped`, not crashed, and the
   log says nothing more. A build tool uv spawned itself (an sdist build) is not
   tracked on Linux; the base set never needs one. Tests:
   `stokesforge-extensions/tests/uv_stop.rs` (a fake uv that sleeps),
   `uv_offline.rs` (real uv, every proxy variable pointed at a closed port; the
   witness is a base set without its wheels).

Not done: a clean-up of the prepared environments under the data folder, a
per-extension interpreter (asked again before doing it), the sentences and
statuses of the first build in the panel (form 641-1).

**Proven on a real Windows 11 desktop (#650, package 1.2.0 built from `main`,
installer test of `app-dist-windows.sh` green):** the job object (taskkill /F
of StokesForge, or of the CLI, with an extension or a script running: the
`python.exe` children are gone within 3 s, no `uv.exe` left), the binary-mode
channel (an extension and the console run, results written, one Ctrl+Z each),
the `file://` mirror with a Windows path (a default environment built in 11 s
with every proxy variable pointed at a closed port, Python 3.12.16, numpy
2.5.3, scipy 1.18.1), the package from an extension's block (lmfit: « It
installs: scipy, lmfit », environment built in about 13 s, reopened at once),
the script console (Run File…, File ▸ Run Script File…, Stop: « Script
interrupted », one Ctrl+Z undoes a run) and Preferences ▸ Python (list,
Choose… with the refusal of a 32-bit Python without numpy, Reset, Remove
Unused). The trial found two defects, fixed by #650: Remove Unused ran
`uv cache prune`, which deleted the default environment (see the Python tab
above), and the tab was empty the first time it was opened. Not seen: the
**Starting…** status (too brief to catch), and the « Preparing Python… » status
was seen on rebuilds, not on the very first build of a session.

**The pure-Python child (#638, lot L1).** The extension process is becoming a
Python process of its own, with no Rust twin: the package
`stokesforge-extensions/python/stokesforge_extension/` holds `__init__.py` (the
author API: `tool`, `ui`, `slider`, `number`, `choice`, `button`, `text`,
`Result`), `_protocol.py` (frames and hello of protocol 1,
standard library only, reusable by another client such as the console of #639)
and `_child.py` (the script). `stokesforge_extensions::python::install` embeds
them with `include_str!` and writes them under a runtime folder the caller
passes (`extension-python-<content hash>/`, a temporary folder then an atomic
rename, so two starts at once are safe). `Launcher::python_child` runs
`<python> -I -B _child.py <extension file>`; the interpreter is an **absolute
path** (a relative one is refused, nothing is ever found through `PATH`; a test
forbids a bare `python`, `py` or `uv` command in the sources), and every
`PYTHON*` and `UV_*` variable is removed from the environment. `PythonStarter`
(`process.rs`) starts it on a fixed interpreter (the tests); the application
uses `UvStarter`, which prepares the interpreter first (above).

Order of start of the Python child: the channel is moved to private
non-inheritable descriptors, fd 0 to the null device and fd 1 to fd 2, **before
anything but the standard library is imported** (Windows: binary mode); then
numpy, then the extension file. A failure there is an `error` without request id
(`python_unavailable` for numpy, `import_error` for the file). Columns are
read-only `float64` views of immutable `bytes`. A watcher thread ends the process
with `os._exit` when the host goes away, but it cannot run while a tool holds the
interpreter lock in C code, so the **host** guarantees the death of the child:
Linux `PR_SET_PDEATHSIG(SIGKILL)` plus a `getppid` check, set from a spawner
thread that lives as long as the process (the signal is tied to the spawning
thread); Windows a job object with kill-on-close held by the process (proven on
a real Windows desktop, #650). Tests:
`stokesforge-extensions/tests/python_{child,lifetime,path}.rs`, which need
`STOKESFORGE_EXTENSION_PYTHON` (an interpreter with numpy; set by
`scripts/python-env.sh`, which prepares the test interpreter with the vendored
uv) and otherwise print `SKIPPED`; with `STOKESFORGE_REQUIRE_PYTHON=1` (CI and
`scripts/test-all.sh`) a missing interpreter is a failure.

The Rust `child` module (the same order of start in Rust, with `take_channel`
and `hard_exit`) serves the fake child `stokesforge-fake-extension` of the
tests; the application no longer has a child mode (`--extension-host` was
removed in #638).

Protocol summary (the detail is the `//!` of `message.rs` and `frame.rs`): each
side sends `hello` with `protocol` first (a mismatch ends the session); a frame
is a capped length prefix, a JSON header (no non-finite number) and a raw
little-endian `f64` block; the host sends a column block once per
(slot, epoch, version) and per source column (known to the host alone),
then `run` (tool, settings, slots, purpose) one at a
time, and the child answers `result` (named outputs, optional notes) or `error`
(kind, message, optional request). Slots are opaque numbers chosen by the host.

**Declaring a panel (#617, UI description v1).** The child's `hello` may carry
an optional `ui` (the protocol stays 1; an extension without one is valid and
gets a plain panel). `stokesforge_extension.ui(title=…, inputs=[(id, label)…],
widgets=[slider(…), choice(…), number(…), button(…), text(…)])` builds it next to
`@tool`; the module docstring is the author's documentation and the JSON shape is
the `//!` of `stokesforge-extensions/src/ui.rs`. `UiDescription::parse` reads the
JSON first: a `type` this version does not know is `DescribeError::UnknownWidget`,
a `version` above `UI_VERSION` is `NewerVersion`, and `Invalid` covers a duplicate
id (inputs and widgets share one namespace), an empty id or label, `min >= max`,
a non-finite number, a default out of bounds or not among the options, a bad
step and an empty or repeated option list. The whole description is refused on
any of these; the process is **kept alive** and `Host::ui()` returns the typed
error for the window to show. The Data field is not a widget: it is the `inputs`
list, one row per column argument.

Settings on the wire are one object `{widget id: value}` (the `settings` of a
`run`; a number for a slider or number, the option text for a list; buttons and
texts carry none). The notes of a result are the same map; `build_write` writes
them on the new and overwritten columns **and on every column the run read**
(the Data columns): they are the source of truth for the values a panel shows
when it is opened again. On a column the run only read, the application adds
`stokesforge:only-read` (the number 1, #767), so that column is never taken for
a result. It is not a setting. Files without it open normally, and a source
annotated before the mark existed is never marked later. A result also carries, per output, `replaces` (the
`inputs` id whose curve it stands for) and, at the top, `rescale` (honoured by the
host for a button only). In Python:
`Result(outputs, notes=settings, replaces={"y2": "y"}, rescale=True)`.

**In the application state (#617, lot B).** `AppState` owns the open extensions
(`stokesforge-app-state/src/extensions.rs`, no egui). The process sits behind
`ExtensionProcess` (`stokesforge-extensions::process`; the real one is `Host`,
an in-memory `fake` under the feature `test-support` serves the tests), started
by a `ProcessStarter`. A drag posts a **preview** (one slot: only the latest
leaves when the process is free) whose answer becomes an entry of a
`PreviewSet`, exposed to the shell only through `AppState::data_previews()`; the
snapshot, and so the export, the save, the grid and the freezing of ranges,
never see it. A release, a typed value, a list pick, a button or Update is a
**commit**: one job, one `apply_extension_write`, one Ctrl+Z. The first commit
creates the result column and, through the write's follow-up, hides the series
of the source and plots a copy of each right after it; later ones overwrite it,
after a question when its content is not one this instance wrote (T6b,
fingerprint of the bits and the length). Several extensions can be open at once
(one instance each, one history): when two results wait for the question, they
are asked one at a time, first come first asked (#618). A finished commit that
waits for the write in flight is replaced only by a newer one of the same
curves; the report of a write whose Data was switched meanwhile records the
result and says nothing of the new Data. A first commit after a
project was saved and opened again finds no result linked in the instance: where
the source's curve is already hidden and a result this extension wrote earlier
(same output name, carrying its notes) is shown, the new result takes that
curve's place and the old one is hidden in the same entry (`Replacement::earlier`).
**One result per curve (#767).** A result belongs to the curve it was computed
from: the next curve gets its own result column, and a curve already worked on
(its notes say so) stays in the list even when its series is hidden. A panel
declared with `keep_results=False` (`ui(…)`, a boolean, `true` when the key is
absent) has one result, which the next curve replaces: in the same entry the
curve it stood for is shown again (`SingleResult`, `give_up_place`) and, when
the next curve's results go to another sheet, the result is a new column there.
A result of the extension found on the attached graph (its notes, after the
hidden curve it stands for, `stood_for`) is never a Data there: Attach takes that
curve, the list shows it once. An earlier result of a
reopened project is taken over only when a curve of it follows a hidden curve of
the **same** source in its layer.

**Rows (#767).** A row can be plotted; to compute on it, it is transposed
first. An extension never works on a row, and neither the actor, the model nor
the write of a result knows of rows. The curve list (`CurveRef`) shows the rows
of the graph before its columns, but the Data is always a column. Picking a row,
or selecting whole rows (opening, Use Selection), goes one of two ways:
- `ui(…, transpose_rows=True)` (a boolean, `false` when the key is absent):
  `Command::TransposeRows`, the command of Analysis, creates or completes the
  linked sheet "Sourceᵀ"; in the graph whose row curve was picked, that curve
  becomes the ordinary curve of the new column (x = the x' column, y = "Row N",
  no row, no error column, same style, name, group, layer and place). One
  history entry (`MacroKind::TransposeRows`), then the column is the Data as any
  other. The ExtensionsState asks (`Effects::transpose`), the AppState runs the
  commands. Only as many rows as there are Data rows are transposed; a refusal
  (text, partial x', an x' on a column without the role Y, which a row curve
  draws and the transposition skips, another group open) leaves nothing and
  shows in the panel.
- without it: nothing is transposed nor sent, and the panel asks the user to
  transpose the row by hand.
Attach to Graph never chooses nor transposes a row. A write-back never hides nor
copies a row curve (`column_of`): its `y` only anchors it to its sheet.
The columns an extension is opened on are kept until its panel is known, so a
panel with two Data rows gets both. Two example extensions, not shipped
(`stokesforge-app/tests/fixtures/extensions/{phase,normalize}.py`), are run end to
end by `stokesforge-app/tests/extension_examples.rs` (real Python child, fixed interpreter). A button may rescale the axes, a slider
never. The widget values follow the notes the extension keeps on its Data column
(U9), an edit of that column says "Data changed" (U10). The client has no busy
timeout while the extension is open; `poll_extensions` is called where the other
background polls are (`server_tick`, `app/server.rs`). Opening a project never
starts an extension; a file is opened after a first-time confirmation kept in
`preferences.json` (`confirmed_extensions`, canonical paths).

Inside a tool the columns are **read-only** `float64` numpy views of the
frame's buffers (`a[0] = 1` raises `ValueError`); a tool returns an array (one
output named `result`), a dict of named arrays, or a `Result(outputs, notes)`.
The extension's folder comes first on `sys.path` and nothing is written next
to it (no `__pycache__`, like [#552](#running-a-script-file-552)).

Log: `<logs>/extensions/<file stem>.log`, emptied at each start, **no size cap**.
`<logs>` is `stokesforge_import::config_dir::log_dir()`:
`<STOKESFORGE_CONFIG_DIR>/logs` when the variable is set, otherwise the XDG state
folder (`~/.local/state/stokesforge/logs` on Linux), otherwise `logs/` in the
local data folder. stdout, stderr, `print` and the traceback of a failing file
or tool all go there; never a file at the root of the home folder.

Tests: `stokesforge-extensions/tests/python_*.rs` (real Python child),
`uv_environment.rs` (uv, with the network, skipped without `STOKESFORGE_UV`),
`stokesforge-extensions/tests/{process,session}.rs` (fake child, real session),
`stokesforge-app/tests/extension_examples.rs` (real child, fixed interpreter),
and the T12 bench `scripts/extension-bench.sh` ([`tests.md`](tests.md)).

## What to know before modifying

- An error *of the script* is not an engine error: it lands in
  `ScriptOutcome::error` with its Python trace. `ScriptError` is reserved for
  **host** failures (thread start-up, engine busy).
- `stokesforge-script/tests/navigation.rs` checks the contract of batch #66: order,
  metadata, lengths, exact values, absence of mutation and identity of
  handles after rename, move, delete/undo and load.
- Run the Python tests: `scripts/python-test.sh`. The tests use a **pinned test
  interpreter** prepared by the vendored uv (`scripts/python-env.sh` exports
  `STOKESFORGE_SCRIPT_PYTHON` and `STOKESFORGE_EXTENSION_PYTHON`; exact pins
  of numpy and scipy in a lock under `vendor/uv/`). Without an
  interpreter a Python test prints `SKIPPED`; `STOKESFORGE_REQUIRE_PYTHON=1`
  (CI, `scripts/test-all.sh`) makes that a failure. The `script_panel`
  scenario (`stokesforge-app-state/tests/`) reads numpy, creates the results and a
  graph, then undoes/redoes the whole from `AppState`. On the robustness side,
  `b7` (Rust ↔ Python boundary in both directions) and `b9` (script under
  constraint) use the same interpreter.
- Never `uv run` to start the runner (it would keep Python a child of uv, out
  of reach of the death-with-the-host guarantee): the host starts the interpreter
  itself.

**To read**: `stokesforge-script/src/lib.rs`, `src/host/engine.rs`,
`src/host/dispatch.rs`, `src/bridge.rs`, `python/pyst/_client.py`,
`python/pyst/_runner.py` (heads).

### Replacing a correction in its source (#212)

`pyst.analysis.baseline(..., replace_original=True)` and
`pyst.analysis.correct(..., replace_original=True)` (and `smooth`, #324)
write into the source Y columns instead of adding columns.
`columns['corrected']` (`columns['smoothed']` for `smooth`) then designates the
original source. Example:

```python
r = pyst.analysis.baseline(y, x, method="constant", points=[(0., 1.)],
                           replace_original=True)
```

The correction is no longer re-editable nor recalculated; its trace and settings
are kept in Results and in the `.stf` (the values of every call are kept, #564:
`keep_results` is ignored).
`auto_recalc` and the additional columns do not apply to
replacement. Formula or calculated columns are refused. A batch that
produces contradictory corrections on the same Y is refused before any
write. The versions of the sources are revalidated in the script's
reservation. The replacement joins its Script macro: Undo reverts all the
corrections of the script at once. The script explicitly asks for the
replacement; the confirmation for shared sources belongs to the interface.
