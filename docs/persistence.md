# Persistence — the `.stf` format

## Frozen boundary

Two functions, one direction each, a whole `Project` in and out and nothing
else:

```rust
save(project: &Project, path: &Path) -> PersistenceResult<()>;
load(path: &Path)                    -> PersistenceResult<Project>;
```

No caller knows the on-disk format. If it ever had to be replaced (Zarr was
considered), nothing above would have to change; since V1 the format itself is
frozen (invariant 12, version rule below). Loading is **complete**: the whole
project fits in memory, and there is no partial or deferred loading.

The session uses the variants `save_with_geometries` and
`load_with_geometries`, which also carry a `NodeId -> WindowGeometry` table
(position and size in logical points). This `window_geometries` block belongs
to the same `.stf` file, but stays separate from the undoable tree. An old file
without this block loads with an empty table. The application passes geometry
changes to the actor and reloads this table both from the File menu and at
startup with a project path.

Column width (#325): the same function carries a second table
`NodeId -> f32` (logical points), `FileBody::column_widths`, in the struct
`ViewTables { window_geometries, column_widths }` that `load_with_report` returns (and
that `save_with_geometries` takes). Same status as the geometries: outside the
undoable tree, `#[serde(default)]` (old file: empty table, the columns
take the default width), keys bounded by `MAX_NODE_ID`, placed before
`save_counter`. On reading, a key with no node and a value that is not
a finite, strictly positive real number (NaN, ∞, ≤ 0) are dropped **one by one**
(invariant 10). The actor does not purge its table on mutation (Ctrl+Z must
get the width back): it is **writing** that does not emit the key of a column
that is no longer in the tree.

Each `WindowGeometry` also optionally carries a `WindowView` (issue #16):
mode `Open`/`Maximized`/`Closed`, collapsed state, stacking rank among the open
windows. `x`/`y`/`width`/`height` always stay the **floating** geometry there;
detaching is never saved (a detached window is written `Open`), and neither is
the position of a detached OS window. Absent `view` = default initial layout; an
unknown mode reads as `Closed`. The views are restored at startup and on every
Open (File > Open with or without the "Save?" confirmation, Recover Projects >
Open) by the same function, `RestoredWindows::from_state`; a file where no
geometry carries a `view` (old file) opens with no window (`new_from_file`); only a
project not read from a file (in-memory demo, tests) opens its first workbook and
first graph.

Columns also carry `file_metadata` (issue #5): the key / value lines of the
header of the imported file (and of the footer if the recipe asks for it), in
order, sections included. Absent = empty list.

Two more additive column fields (#565), written only when non-empty and read
back as empty when absent (`#[serde(default)]`): `original_header` (the header
lines of the imported file as they stood for the column: key / value pairs like
`file_metadata`) and `note` (the free text of the "Note" window). The witness
`v1-before-column-notes` freezes the file without them. A version that does not
know them ignores them and loses them if it saves the file again.

## The format is not written into the model

`stokesforge-core` derives no `Serialize`/`Deserialize`. This crate defines its
**own transport structs** (`schema.rs`, private to the crate) and writes by hand
the conversions to/from the model (`convert.rs`).

The on-disk schema is therefore an explicit object, versioned independently of
the core types: renaming a model field without breaking the files already
written will cost only one conversion function to adjust.

Direct consequence for whoever adds a field to the model: **it will not appear
in the file** until `schema.rs` and `convert.rs` have been touched. This is not
an oversight of the format, it is its point.

## File layout

```text
octets 0..4   signature "STKF"
octets 4..8   FORMAT_VERSION, u32 little-endian
octets 8..    corps MessagePack (FileBody), rmp_serde::to_vec_named
```

The body lists the nodes in **pre-order from the root**
(`Tree::walk_all`): two successive saves of the same project produce
**byte-for-byte** identical files.

The numeric column buffers escape the generic MessagePack encoding: they are
written as raw little-endian bytes through `serde_bytes` (8 bytes per `f64`),
not as an array of elements. A million points weigh 8 MB on disk, not an
inflated multiple due to per-element encoding.

## Five properties held from version 1

Adding them afterwards would cost a migration.

1. **Atomic write.** `save` writes to a temporary file in the same directory as
   the destination, then renames it onto the target. A reader never sees a
   half-written file; a write that fails leaves no trace on the destination. A
   target that carries the `STKF` signature but cannot be read (interrupted
   copy, undecodable body, or a body that `load` would refuse: inconsistent
   model) is **not** overwritten: `UnreadableTarget`, and the user moves the
   file or chooses another name. The full rebuild is done only for a target
   that the process has never loaded or written. A foreign or empty target
   stays replaceable.
2. **Version number first**, read and checked **before** touching the body
   (`version.rs`: `read_header`, then `decode_body(version, octets)`, one
   `match` per version, shared by `load` and by the counter reading of `save`).
   Newer file → `UnsupportedVersion` (S1: no degraded reading, the message says
   to update StokesForge, key `error-file-too-new`); file that is not a
   StokesForge file → `NotAStokesForgeFile`. Never an attempt to decode a body
   that is not understood.
3. **Missing value ≠ empty string.** `None` against `Some("")` for text;
   numeric `NaN`s are written and read back **bit for bit**
   (`to_le_bytes`/`from_le_bytes` keep the exact bit pattern).
4. **Persisted `NodeId` counter.** `next_id_hint` is the **next** identifier to
   allocate, not the largest one allocated. On loading, the counter restarts at
   `max(valeur persistée, plus grand id lu + 1)`: a file written by a buggy
   version cannot make it go backwards.
5. **Unknown fields ignored on reading.** `rmp_serde::to_vec_named`
   serializes each struct as a **named map**, which makes the file
   self-describing. Every field added after version 1 carries
   `#[serde(default)]`, so that an older file that does not carry it
   stays readable.

The choice of MessagePack follows directly from property 5: `bincode`
encodes structs as **positional** tuples — adding a field shifts
everything after it, and removing one is just as breaking.

## The history is not in the file

The `.stf` carries **neither an undo stack nor history labels**:
`stokesforge-persistence` does not even depend on `stokesforge-commands`. The
`label` fields of the schema are those of the *windows* (`WindowMeta::label`),
unrelated. A reopened project starts from an empty history, so no history
sentence survives the language of the session that wrote it (issue #46: the
finding "the `.stf` saves French sentences" was inaccurate).

If the history is ever written, the path is laid out: `HistoryLabel` is
already structured data. It will need a transport type in `schema.rs`
(without `serde` in `stokesforge-commands`, as for `stokesforge-plot`) and the
same degradation as `KindRecord` — an unknown variant name captured in a
`RawVariant`, rendered by a generic label, never a read failure
(invariant 10).

## Unknown variants: the loss is bounded to the node

Property 5 covered only **fields**, not enum **variants**. `serde` derives an
externally-tagged enum decoding that cannot recover: an unknown variant name
made the enum fail, so the node, so the **whole file**.

`KindRecord` and `PlotTypeRecord` now write their
`Serialize`/`Deserialize` by hand (`unknown.rs`). The principle: first decode
the value that follows the variant name into a generic tree
(`rmpv::Value`), re-encode it, then *try* to decode it again as a known
variant — through `rmp_serde`, never `rmpv::ext::from_value` (the latter
represents enums by **index**, a different convention from the one this format
writes). If the attempt fails, the raw name and content are kept in a
`stokesforge_plot::RawVariant`.

This is what bounds the loss to **that single node** (or that single series)
instead of the whole file, and what makes an unknown variant **survive two
successive saves unchanged** (battery `b19`, which relies on the deterministic
writing checked by `b20`). `RawVariant` knows neither `serde` nor MessagePack:
it carries only opaque bytes, already encoded as read, and only this crate
knows how to reinterpret them.

One detail that cannot be seen from here but without which none of this
holds: the degraded node must then **pass tree validation**. An unrecognized
kind counts as a window, so a folder accepted it; a workbook and a sheet did
not — and a degraded column under its sheet therefore made the whole file
fail, exactly where the degradation was meant to help. The three containers
accept it since then (`stokesforge_core::NodeKind::accepts_child`, battery
`b19`).

The trade-off is accepted and documented: the detour through `rmpv::Value`
copies the bytes of a column once or twice more than a direct decoding.
Nothing measures the cost of `load`/`save` today; it is a cost to watch if the
format ends up carrying much larger columns.

## Version rule: every V1 file can be read back up to V3

**One exception, the number is chosen per file (#784):** format 2 is written only
for a file that needs it (see "Linked transposed sheets"), format 1 otherwise.
Both schemas are the same `FileBody`, so an additive field added later goes into
both and regenerates both witnesses.

Software of version N reads back any file of version ≤ N and **migrates it in
memory** to the current model; it writes it in its own version, never in an
older one. A newer file is refused (S1). What cannot be fixed after V1 is
**what V1 writes**, and what it does with a newer file.

| Schema change | Version number |
|---|---|
| adding a `#[serde(default)]` field, a variant read with a fallback | stays (additive); regenerate the current witness |
| removing or renaming a field or a variant, changing the meaning of a value, of the unit, of the order of a positional list | **goes up** |

**Retired kind: the matrix (#785).** The one exception to "removing a variant
raises the number", decided by the user (form 785-1). The `Matrix` node had no
content and no editor. It was removed without raising `FORMAT_VERSION`, because
older versions still read the files written now (they simply hold no matrix).
Reading a file that holds one drops the node and its entry in its folder,
silently; its geometry and any other per-node view data go with it, its
identifier is never given again, and the next save writes nothing of it: its
name, label and comment are lost. The reader recognises the kind by its name in
the unknown-variant fallback ("Unknown variants" below, `drop_retired_nodes`);
every other unknown kind is still kept and written back. The name `Matrix` is
therefore not to be reused for a node kind. A matrix pasted from an older
version running beside this one is dropped the same way. Every frozen witness file
holds one (`MBook1`) and is not edited (`tests/old_matrix.rs`); the current
witnesses, regenerated since, hold none.

**Risk of an additive field.** It can ship in a `Z` version (1.0.1) or a `Y`
version, without raising `FORMAT_VERSION`. But an older version that reads and
then **re-saves** the file ignores the field and loses it, without a message.
Each additive field is therefore announced in the CHANGELOG. A breaking change
of the format raises `FORMAT_VERSION` and requires an `X` version.

**Format N frozen.** As soon as format N+1 exists on a branch (`vN`), format N
is frozen on all the other branches: touching it would produce files that the
N+1 branch migrates badly, or data lost without a message. Only the branch of
format N+1 changes the schema.

When the number goes up (V → V+1): copy the schema of V to `schema/vV.rs`, add
the function `vV → courant` there, add its arm in `version::decode_body`,
freeze the witness (`tests/witnesses/vV/`, never modified) and create the witness
`vV+1/`. `FORMAT_VERSION` is never changed "just to try": the CI (`scripts/versions-aligned.sh`, `fmt` job) requires the file `tests/witnesses/vN/project.stf` as soon as `FORMAT_VERSION` = N.

**Witness files** (`tests/witness_files.rs`, `tests/witnesses/v1/project.stf`):
the witness project exercises all the node, column and series types, with
non-default values everywhere. Two guards: the file reads back as exactly the
project (tree, view tables, clean report); saving this project gives back
exactly the bytes of the file (drift of the written format requires a
decision). Explicit regeneration: `STOKESFORGE_REGENERATE_WITNESSES=1 cargo
test -p stokesforge-persistence --test it witness_files::regenerate -- --ignored`.

**Stable order**: the view tables are `BTreeMap`s in the body
(`window_geometries`, `column_widths`); two saves of the same project
give the same bytes (`tests/deterministic_views.rs`).

**Input fingerprint** (`inputs_digest`, S3): part of the format. Its input byte
and the FNV-1a are frozen by `the_digest_is_frozen_on_known_inputs`
(literal values); changing it would make every calculation of the files already
written stale on reading.

## Column source: no longer written (#633)

The link of an imported column to its file (`import_source`: path, recipe,
column index, block rank, issue #7) and its menu entry Refresh from Source were
removed. `ColumnMeta` has a plain `imported: bool` instead: the column came from
an import. It is metadata like `note`: no version, no fingerprint, never read by
a formula. It only decides whether the first change to an untouched "Raw Data"
sheet renames it to "Sheet1" (#488), so that behaviour is unchanged.

- **Writing:** nothing writes `import_source` any more, and `imported` is
  written only when `true` (`skip_serializing_if`). The recipe mirror
  (`recipe_record.rs`) and the dependency `persistence → import` are gone.
- **Reading:** `KindRecordKnown::Column` keeps `import_source` as
  `Option<serde::de::IgnoredAny>`: the old record is skipped without being
  decoded, and its presence reads as `imported = true`. A column written with
  neither field reads as not imported.
- **Why no version bump:** the field is gone from new files but the readers
  from v1.0.1 on give every column field a default (`#[serde(default)]`), so
  those versions read a new file; they just see no source. A version up to 1.2
  that opens a new file shows no source and no Refresh from Source for the
  columns, and an old file re-saved by this version keeps every visible thing.
  `FORMAT_VERSION` stays 1.
- **Witnesses:** `tests/witnesses/v1/project.stf` regenerated (its sourced
  column now carries `imported`); the file as it was before is frozen in
  `tests/witnesses/v1-before-source-removal/`, and
  `a_file_written_with_a_column_source_reads_back_as_imported` reads it clean.

The sections about the recipe below (`join_lines`, detector fields,
`sheet_name_from_file`) describe the record that column source used to hold,
and are kept as history.

## Import recipe: `join_lines` (#488)

`SubheaderRolesRecord` (the recipe stored with the source of an imported
column) gained `join_lines` (`bool`, `#[serde(default)]`): Long Name and
Comments ranges of several sub-header lines are joined with a space. **Absent
means false, the reading from before: the first line of the range only**, so a
stored range `1` to `2` keeps its meaning in an older file and `FORMAT_VERSION`
stays 1 (changing the meaning of the range would have raised it). a recipe opened in the import window is switched
to true. Witness `tests/witnesses/v1/project.stf` regenerated. A 1.0 that opens
and saves the file again loses the field (CHANGELOG).

## Import recipe: the detector fields (#488)

`ImportRecipeRecord` stores six more fields, all `#[serde(default)]`:
`main_until_marker` (`Option<String>`), `header_props` (`Vec<HeaderPropRecord>`,
with `PropFieldRecord` and `PropTargetRecord`), `skip_text_rows`, `format`
(`FileFormatRecord`: `Table` or `Jcamp`), `name_unit_slash`,
`strip_unit_brackets`. A record without them reads the reading from before
(plain table, no header property, no marker), so **`FORMAT_VERSION` stays 1**
and every existing `.stf` loads. Witness `tests/witnesses/v1/project.stf`
regenerated with non-default values. A 1.0 that opens and saves the file again
loses the six fields (CHANGELOG).

**Limitation (user decision, 2026-11-09).** Refresh from Source re-read the
source file with the stored recipe as it was; the feature is gone (#633).

## Import recipe: `sheet_name_from_file` (#488)

`ImportRecipeRecord` gained `sheet_name_from_file` (`bool`, `#[serde(default)]`):
the worksheet takes the file name even when the file has a title. Absent means
false, the reading from before (the title names the sheet when the recipe
reads one), so **`FORMAT_VERSION` stays 1**. Witness
`tests/witnesses/v1/project.stf` regenerated. A 1.0 that opens and saves the
file again loses the field (CHANGELOG). The same field is in
`import_recipes.json` (preferences, not the `.stf`); the same file also holds
`not_automatic`, the names of the old templates kept but not applied by
themselves (F1 of #488), absent in an older file and ignored by an older app.

## Linear combination: additive field (#644)

`CalculationRecord` gained `references` (the reference columns of a
`combination` calculation, same shape as `aux`), `#[serde(default,
skip_serializing_if = "Vec::is_empty")]`: only that operation writes it, so the
bytes of every other calculation are unchanged. The references are read live
(no frozen copy, unlike the `aux` of a correction); every identifier of the
list is bounded by the largest id like the others, and the shape rule (1 to 8
distinct references for a combination, none for any other operation) is
`stokesforge_core::validate_references`, applied at write and at read. An older
build reads the operation kind `combination` as unknown and discards the
calculation (invariant 10); if it saves the file again the calculation is
lost, hence the CHANGELOG line. Witness `tests/witnesses/v1/project.stf`
regenerated with one combination (added last, so no existing id moves); the
file before the change is kept in `tests/witnesses/v1-before-combination/`.

## Symbol density: additive field (#547)

`SymbolSpecRecord` gained `every` (`u32`, one symbol every N data rows),
`#[serde(default = "default_symbol_every")]` returning **1** (a plain
`#[serde(default)]` would read 0). A file without it reads 1, every point as
before, so **`FORMAT_VERSION` did not move**. The model type `SymbolEvery` is
never zero: a hostile 0 in a file reads as 1, no panic (invariant 10); there is
no upper cap. An older version that opens and re-saves the file drops the field
without a message. Witness `tests/witnesses/v1/project.stf` regenerated with a
non-default value.

## Frame sizes: additive fields (#394)

`PlotSpecRecord` gained `frame_widths` and `frame_heights` (`Vec<f64>`, points;
`#[serde(default)]`): the width of the plot area (the frame) of each grid column
and its height for each grid row; the axis bands and the title band are added
around it. They are not the worksheet `column_widths` of the view tables.
**`FORMAT_VERSION` did not move**: a file without them reads as empty vectors,
which **mean 480 × 360 pt shared equally, axis bands and title band inside, for
good** (changing that meaning would be a breaking change). They are written as
the spec holds them, unsanitized (a hostile value, extra entries beyond the
grid): `PlotSpec::sanitized_frame_widths()` / `sanitized_frame_heights()`
sanitize on read, the file is never rewritten for it. A legacy graph is given
its frames by its first edit, never at load (invariant 1). An older version that
opens and re-saves the file drops the two fields without a message: the figure
goes back to 480 × 360 pt. Witness `tests/witnesses/v1/project.stf` regenerated
with non-default frames; `schema.rs` keeps the old-record test.

## Fixed figure and plot area position: additive fields (#405)

`PlotSpecRecord` gained `fixed_figure` (`bool`), `figure_left` and `figure_top`
(`Option<f64>`, points), all `#[serde(default)]`: "Figure size = Fixed" and the
distance from the left and top edge of the image to the first plot area. A file
without them reads **Grows with the axes** and **Auto** (what #394 did), so
**`FORMAT_VERSION` did not move**. They only mean something with stored frames
(a legacy graph ignores them; setting one fixes the frames in the same command).
Written as the spec holds them; `PlotSpec::sanitized_figure_left()` /
`sanitized_figure_top()` read them (non-finite or negative = Auto, clamped to
`[0, MAX_FRAME_SIZE]`). An older version that opens and re-saves the file drops
them without a message. Witness `tests/witnesses/v1/project.stf` regenerated
with non-default values; `schema.rs` keeps the old-record test.

## Free placement: additive fields (#398)

`PlotSpecRecord` gained `layer_placement` (`LayerPlacementRecord`: `Grid` or
`Free`) and `PanelSpecRecord` gained `free_frame` (`Option<FreeFrameRecord>`:
`left`, `top`, `width`, `height` in points; the plot area of a cell, on its base
layer only), both `#[serde(default)]`. A file without them reads **Grid** and no
frame, so **`FORMAT_VERSION` did not move**. An unknown placement value (newer
file) reads `Grid` (`#[serde(other)]`, invariant 10). They are written as the
spec holds them, unsanitized (negative `left`, hostile numbers):
`PanelSpec::sanitized_free_frame()` reads them (missing or non-finite = the
fallback frame, sizes clamped to `[MIN_FRAME_SIZE, MAX_FRAME_SIZE]`, positions
to `+-MAX_FIGURE_EXTENT / 2`). `frame_widths`, `frame_heights`, `figure_left`
and `figure_top` stay stored and are ignored while the graph is free. An older
version that opens and re-saves the file drops both fields without a message: the
graph comes back as a grid of 480 x 360 pt shared equally, or as the stored
`frame_widths` say. Witness `tests/witnesses/v1/project.stf` regenerated with a
free graph; `schema.rs` keeps the old-record test.

## Free placement: the page (#426)

`PlotSpecRecord` gained `free_page` (`Option<FreePageRecord>`: `left`, `top`,
`width`, `height` in points, the stored page coordinates of `free_frame`),
`#[serde(default, skip_serializing_if = "Option::is_none")]`. A file without it
reads no page, which is today's layout (the figure is the bounding box of the
cells), so **`FORMAT_VERSION` did not move**. It is written as the spec holds
it; `PlotSpec::sanitized_free_page()` reads it (a non-finite number reads no
page, sizes are clamped). The page exists only in Free: leaving Free
(`compose::set_grid_placement`) clears it, and Undo brings it back. An older
version that re-saves the file drops it without a message (the figure goes back
to the bounding box). Witness `tests/witnesses/v1/project.stf` regenerated with
a page; the old-record case is in `schema.rs`, the hostile case in
`b13_hostile_free_frames...`.

## Graph font and text scale (#545)

`PlotSpecRecord` gained `text_font` (string, empty = the embedded default) and
`text_scale` (`Option<f64>`, a multiplier, absent = 100 %), both
`#[serde(default, skip_serializing_if = …)]`, and `AnnotationSpecRecord` gained
`follows_graph_size` (bool, `#[serde(default, skip_serializing_if = "Not::not")]`):
a free text created since #545 follows the axis-title size times the scale, while
every text read from an older file reads `false` and keeps its stored `size`. A
graph without them writes the same bytes as before, so **`FORMAT_VERSION` did
not move**; `tests/witnesses/v1` was regenerated with non-default values and the
previous witness is kept as `v1-before-text-settings` (it reads back with no font,
no scale and texts that do not follow the graph). `PlotSpec::graph_text()` reads
them (a non-finite scale is 100 %, others are clamped to 25 to 400 %). An older
version that re-saves the file drops them without a message. The hostile case is
in `b13_spec_bounds`.

`AxisSpecRecord` also gained `tick_label_size` (`Option<f64>`, the size of the
tick numbers of that axis, `#[serde(default, skip_serializing_if = "Option::is_none")]`;
absent = Auto). An axis without it writes the same bytes as before, so
**`FORMAT_VERSION` did not move**; `tests/witnesses/v1` was regenerated with a
non-default value (`v1-before-text-settings` keeps the previous one, which reads
back with Auto tick numbers). An older version that re-saves the file drops it
without a message.

`AxisSpecRecord` also gained `tick_label_family`, `tick_label_bold`,
`tick_label_italic` and `tick_label_color` (#756: the font, face and colour of
the tick numbers), each written only when set, so an unstyled axis writes the
same bytes and `FORMAT_VERSION` did not move. An older version drops them when
it saves.

## Regular Grid: the empty space around the grid (#505)

`PlotSpecRecord` gained `grid_slack` (`Option<GridSlackRecord>`: `left`, `top`,
`right`, `bottom` in points), `#[serde(default, skip_serializing_if =
"Option::is_none")]`: the empty space the page keeps outside the outer cells of a
Regular Grid after an outer edge was pulled inward. A file without it reads no
space, which is today's layout, and a graph without space writes the same bytes as
before, so **`FORMAT_VERSION` did not move** and `tests/witnesses` are unchanged.
It is written as the spec holds it; `PlotSpec::sanitized_grid_slack()` reads it
(non-finite or negative reads 0, each side at most `MAX_FRAME_SIZE`, the two sides
of an axis together at most `MAX_FRAME_SIZE`). Read only on the grid: leaving the
grid (`compose::set_free_placement`) and returning to it (`set_grid_placement`)
clear it, and a graph that goes Free keeps its image as its `free_page`. An older
version that re-saves the file drops it without a message (the figure shrinks to
the grid). The hostile case is in `b13_spec_bounds`.

### Stacking and layer background (#398, batch 2a)

`FreeFrameRecord` gained `stack` (`i32`, the stacking key) and `PanelSpecRecord`
gained `layer_background` (string, empty = Auto), both `#[serde(default)]`: a
file without them reads stack 0 (creation order) and Auto, so **`FORMAT_VERSION`
did not move**. A `layer_background` that is not a `#RRGGBB[AA]` color reads
Auto (invariant 10). An older version that re-saves the file drops both without
a message: the layers come back in creation order with no background. Witness
`tests/witnesses/v1/project.stf` regenerated (a layer with `stack = -3` and a
background); `schema.rs` keeps the old-record test.

## A kept formula: same parts, no format change (#433)

A formula the field could not read is stored in the shape `formula_parts`
already holds: the identifiers that resolved as `Column(id)` and everything
else as `Text`. `A+Z` with no column Z is `[Column(A), Text("+Z")]`; a literal
out of range (`1e400`) is split in two `Text` fragments so that it does not
compute. No variant, no field, `FORMAT_VERSION` did not move. The reason is not
stored: it is recomputed from the parts when the file is open, so the same
file shows the same frame. A version that did not know the shape reads the same
file, shows the text and leaves the column empty (its cells are not framed
there). `crates/stokesforge-persistence/tests/formula_roundtrip.rs`
(`a_kept_formula_round_trips_…`). When the session loads such a file and the
missing column or sheet is now there, the actor binds the formula before the
first recalculation, with no history entry (`stokesforge-session/src/actor.rs`,
`bind_kept_formulas_at_load`; `session.md`, "Binding a kept formula"); nothing
changes in what is written.

## Formulas that read another sheet: additive field (#403)

The `Column` record gained `formula_remote` (`Vec<RemoteRefRecord>`, each
`part`, `sheet`, `prefixed`; `#[serde(default)]`), beside `formula_parts`:
`part` is the index of a `Column` fragment of `formula_parts`, `sheet` the
**identifier of the sheet** it is read in (the workbook is read from the tree,
so moving the sheet keeps the reference), `prefixed` whether the user wrote the
`Sheet3!` prefix (false for the paired X column of a remote `at`).
Since #556 the grammar also reads a prefixed column row by row (`Sheet3!B - 1`):
nothing is stored differently, so a file that holds such a formula, which an
older version kept uncomputed, now computes at load (a grammar change, not a
change of stored meaning; `FORMAT_VERSION` stays 1).
`formula_parts` and `FormulaPartRecord` did not change. **`FORMAT_VERSION` did
not move**: a file without the field reads no remote reference, and the field
is **not written** for a formula that reads its own sheet only, so such files
are byte-identical to before. A side field rather than a new fragment variant
because a 1.0.x reader then keeps the column and its formula, and shows the part
as `#REF` (a column outside its sheet), instead of turning the whole column into
an unknown node. That reader, if it saves the file again, drops the field
without a message: the formula then reads `#REF`.

Read bounds: `sheet` is bounded by `check_node_id` (`MAX_NODE_ID`, invariant 7,
the file is refused like any identifier beyond it). A `part` out of range or
pointing at a text fragment is dropped; a `sheet` that is missing or not a sheet
loads and shows `#REF` (invariant 10). The sheet identifiers named by remote
references are never reassigned (`Project::from_tree`). Witness
`tests/witnesses/v1/project.stf` regenerated with two remote formulas (same
workbook, other workbook); tests in `tests/remote_formula.rs` and the forged
files of `lib.rs` (`tests`). The object clipboard goes through the same
conversions: pasted in its own project, a workbook keeps a reference to a sheet
outside the copy and follows the one inside it; pasted in another project, the
reference to a sheet outside the copy is `#REF`.

The same witness (#412) also holds the sheet `Formules` (not transposed, #430):
one formula column per family of the grammar (operators, `^` with its right
associativity, comparisons, `if`, row-wise functions, and `at`, `max`, `min`,
`mean`, `sum`, `std`, `integral` with an X range), regenerated additively. The
golden test `stokesforge-session/tests/formula_witness.rs` loads it, recalculates
it in `Targeted` and `Full`, and compares the literal formula texts and the
literal values (computed by hand, `==`): a renamed function, a changed
associativity or a changed text of the witness fails it. Regenerating the
witness with other formulas means editing that table by hand.

## Sheet of an untouched import: additive field (#488)

The `Worksheet` record gained `raw_modified_base` (`Option<String>`,
`#[serde(default)]`): the base of the name the sheet takes at the first change
to an imported column ("Sheet", « Feuille »), present only while the sheet is
the untouched "Raw Data" of a new workbook per file. It is **not written** on a
sheet without the mark, so every file that has none is byte-identical to before
(the `v1` witness did not change) and a file without the field reads no mark.
**`FORMAT_VERSION` did not move.** A 1.0 reader keeps the sheet and ignores the
field; if it saves the file again, the field is dropped without a message and
the sheet keeps its name for good. Tests: `tests/raw_sheet_mark.rs`.

## Mixed-type columns: additive change, no migration

`ColumnType::Mixed` ([`data-model.md`](data-model.md)) added
one variant to `TypeRecord` and one to `ValuesRecord`. **`FORMAT_VERSION` did
not move, and there is no migration function.** Both directions rely on
mechanisms already in place:

| Direction | What happens |
|---|---|
| old file, today's reader | nothing changed for it — the three historical variants and their encodings are intact, homogeneous columns are written byte for byte as before |
| today's file, yesterday's reader | the variant name `Mixed` is unknown to it, its strict decoding of the column fails, `unknown.rs` puts it into `KindRecord::Unknown`: it loses **this column**, not the file, and a re-save gives it back unchanged |

The second row is what makes the choice not to increment `FORMAT_VERSION`
defensible, and this is why it is **tested**
(`b19_an_unknown_column_type_loses_only_that_column`) rather than
assumed. Incrementing would have had a cost with no counterpart: *all* the
files written afterwards, mixed column or not, would have become unreadable by
earlier readers.

Same mechanism, without a variant this time, for the **free texts** of a
panel (issue #35): `PanelSpecRecord::annotations`, a
`#[serde(default)]` field — an older file reads back without text, an older
reader ignores the field (it loses it on re-save). Round trip held
by `a_non_trivial_plot_spec_round_trips_intact`.

Width and alignment of a free text (#244): `AnnotationSpecRecord::width`
(`Option<f64>`) and `align` (`TextAlignRecord`), `#[serde(default)]` — an older
file reads back without width, centered. Same round trip; `TextFontRecord` (titles,
axes, legend) receives the same two fields.

Likewise for the **graphic objects** (issue #76): `PanelSpecRecord::shapes`
(`ShapeSpecRecord`, `ShapeKindRecord`), `#[serde(default)]`; same round trip
held by `a_non_trivial_plot_spec_round_trips_intact`.

Likewise for the **font and size of text boxes** (issues #77, #78):
`TextFontRecord` (`family`, `size`) as a `#[serde(default)]` field of
`PlotSpecRecord`, `PanelSpecRecord`, `AxisSpecRecord` (`title_font`) and
`LegendSpecRecord` (`font`), and the colors `PanelSpecRecord::title_color` and
`LegendSpecRecord::color` (#90, `#[serde(default)]`: absent = automatic), and `font` on `AnnotationSpecRecord` — absent from
an older file = the font of the graph. Round trip held by
`a_non_trivial_plot_spec_round_trips_intact`.

Likewise for the **moved texts** (issue #53): `TextAnchorRecord` as a field
`#[serde(default)]` on `PlotSpecRecord` (title), `PanelSpecRecord` (panel
title), `AxisSpecRecord` (axis title) and `LegendSpecRecord` (legend) —
absent from an older file = the text stays at its default place. A non-finite
anchor read from the file is kept as is; it is the rendering that
ignores it. Round trip held by `a_non_trivial_plot_spec_round_trips_intact`.

### Why three parallel arrays and not an array of enums

`ValuesRecord::Mixed` carries `{ tags, numbers, texts }`: one tag byte
per row (`0` empty, `1` number, `2` text), then only the values that
exist — the numbers in raw little-endian like `Float`, the texts one after
the other.

The reason is the same as the one that makes numeric columns written as raw
bytes: `to_vec_named` serializes an enum by the **name** of its
variant. A `Vec<MixedCellRecord>` would have written the string `"Number"` —
seven bytes — in front of each eight-byte value. With the parallel arrays,
a column of a million mostly numeric points weighs 9 MB instead of 16, and
`NaN`s as well as `-0.0` go through bit for bit.

The price is a consistency to check on reading: the tags must announce exactly
what the two arrays carry. Any inconsistency — unknown tag included — is a
`Corrupt`, never a silent shift of all the following rows. Same policy as
`BadFloatLength`.

## Read bounds

`MAX_NODE_ID` = 10¹². Any node identifier — or `next_id_hint` — above it is
refused **as soon as it is read**. Very far from `u64::MAX`, where
`IdAllocator::next` would refuse anyway, but early enough that a forged file
cannot bring an unusable project into memory (battery `b4`).

`MAX_COLUMN_ROWS` (`stokesforge_core::column`). A column for which the file
announces more rows (`tags.len()` for `Mixed`, `octets / 8` for `Float`,
`values.len()` for the old `Text`) is refused as `Corrupt`
(`ConvertError::TooManyRows`, helper `check_rows`) **before** any allocation
(#316). 

**Global cell budget (B1, #316).** `load_with_limits(path,
LoadLimits { max_bytes, max_cells })` sums the declared lengths of all
the columns (`check_cell_budget`: `tags.len()`, `octets / 8`, `values.len()`)
once the body is decoded and **before** `record_to_kind`, therefore before any
allocation of a model column; above the limit, `PersistenceError::TooManyCells
{ path, cells, limit }` (key `error-file-too-many-cells`). Default
`DEFAULT_MAX_CELLS` = 1 billion; adjustable in File › Preferences › General
(millions of cells, from 1 to 10,000, key `max_cells_m`, `Action::SetMaxCellsM`).
CLI, scripts and `load_with_limit` keep the default value
(`LoadLimits::default()`). Witnesses: `tests/cell_budget.rs`, battery `b3`.

**Decoding copies (#316).** `unknown::deserialize_with_fallback` frees the
captured `rmpv::Value` as soon as it is re-encoded, before building the known
record; the failure path (unknown variant) reads the value again from the
re-encoded bytes. Measurement (`VmHWM`, one column of 20 M `f64`, 160 MB file,
test build): peak 631 MB before, 475 MB after (-25 %).

**File size cap on opening (A2, #316).** `load_with_limit`
(and `load_with_report`, which takes `DEFAULT_MAX_FILE_BYTES` = 512 MB) reads
the size through `metadata().len()` and refuses above the limit with
`PersistenceError::TooLarge { path, size, limit }`, **before** any reading;
exactly the limit passes. The reading itself is bounded (`take(limite + 1)`)
in case the file grows between the measurement and the reading. The `.stf` is
**not compressed**: its size on disk is its uncompressed size, so there is no
second check to make against a "small file that inflates" (memory inflation,
for its part, is bounded by `MAX_COLUMN_ROWS`). The limit is adjustable in the
preferences (File › Preferences › General, 512 MB by default, from 16 MB to
16 GB, no "unlimited"); the application reads it **before** starting the
session (`main.rs`, `session_for_startup`). A refusal on opening leaves the
current project and path unchanged (`open_project`). On saving, a file that
exceeds the limit is still written, but a warning (`status-saved-over-limit`)
replaces "Saved to" and says how to raise it.

## What to know before modifying

- **Reread `docs/archive/rustrewrite/format-fichier-plx.md`** before touching
  the schema: several options are already ruled out there with their reasons.
- Every new field carries `#[serde(default)]`. Without it, yesterday's file
  becomes unreadable.
  Example: `AxisSpecRecord::mirror` / `tick_labels` (#176, the latter true by
  default); `ticks` (#344, **true** by default, otherwise an old file would lose
  its tick marks), `minor_ticks` (#344, false if the field is missing: an old file has
  no minor ticks; true for an axis absent from the file, like a new axis),
  `minor_tick_count` (`Option`, `None` = automatic) and `label_every` (1 by
  default), `tick_length` / `minor_tick_length` / `tick_width` (`Option`,
  `None` = automatic) and `tick_mark_color` (empty = scale color),
  the "Advanced" settings of the tick marks (#344; the raw value is kept, the
  rendering bounds it), and `tick_direction` (`TickDirectionRecord`, unknown value read
  as `Out`, test `an_unknown_tick_direction_reads_as_outward`); the text colors (`PlotSpecRecord::title_color`,
  `AxisSpecRecord::title_color`/`tick_color`) — an older file
  reads back with empty strings, that is, in automatic color (test
  `a_spec_from_before_the_text_colors_reads_back_as_automatic`). Or
  `FileBody::saved_colors` (saved colors of the project), placed before
  `window_geometries` and `save_counter`, which must stay the last field.
- **The direction of an axis (#344) is not normalized by persistence.**
  `AxisSpecRecord::inverted` stays written as is, and `range_min` /
  `range_max` too: the file gives back what it was given, byte for byte
  (common witness unchanged: `inverted` with bounds (-1, 10)). The direction is
  read from the order of the bounds (From > To = inverted axis); it is
  `AxisSpec::orient` that brings an axis back to its canonical form, called **on
  opening** by the session (`load_project`, project not yet installed: no
  command, no history) and by `pyst.set_graph` / `pyst.plot`. The rendering of
  an axis and that of its oriented equivalent are identical.
- `tests/roundtrip.rs` checks the round trip; on the robustness side, `b2`
  (persistence), `b3` (malformed then semantically hostile files), `b13`
  (bounds of a `PlotSpec` coming from disk), `b19` (file written by a newer
  version), `b20` (two writers on the same file).

**To read**: `stokesforge-persistence/src/lib.rs`, `src/schema.rs`,
`src/unknown.rs` (heads).

## Overlaid layers and roles X2…Y4 (#167, #168)

`PanelSpecRecord::overlay` (`OverlaySpecRecord { x_top, y_right, layer }`,
absent = ordinary layer; `layer` `#[serde(default)]` = 0, layer with no role)
and `RoleRecord::X2`…`Y4` are added to the schema; files
without them read back as before. The runtime addresses (`AnnotationRef`,
`ShapeRef`, `TextTarget`) carry the layer index, nothing of it is written:
only the anchored texts stay stored in their layer.

`KindRecord::Column::x_prime` (#164, `Option<f64>`) and
`SeriesSpecRecord::row` (#166, `Option<u64>`) are added to the schema, both
`#[serde(default)]`: files without them read back as before (`None`). A
non-finite x' read from a file is brought back to `None`.

`SavedColorsRecord::gradients` (#178, list of `{ name, stops }`, `#[serde(default)]`)
carries the saved palettes of the project.

`SeriesSpecRecord::group` (#177, `Option<u32>`): `#[serde(default)]`, files
without it read back without a group. `PanelSpecRecord::group_names` (#197,
list of `{ group, name }`, `#[serde(default)]`): the group names; absent,
all groups carry their automatic name, and an empty name read from a file
is dropped. `PanelSpecRecord::group_gradients` (#213, list of
`{ group, stops }`, `#[serde(default)]`): the stops of the palette chosen by a
group; absent, no group has a palette, and an entry without stops is
dropped.

## Object visibility (#81, #85)

The visibility of series was already carried by `SeriesSpecRecord`.
`AnnotationSpecRecord::visible` and `ShapeSpecRecord::visible` complete it;
absent fields read back as `true`. Hiding deletes neither data,
style, position nor rank. The Object Manager panel does not go into the `.stf`:
its opening is a preference of the person.

`PlotSpecRecord::title_visible`, `PanelSpecRecord::title_visible` and
`AxisSpecRecord::title_visible` also carry the visibility of titles.
These absent fields read back as `true`: earlier files keep all
their titles visible. The format number does not change for the addition of
these fields with a default value. The label of an `EditPlotSpec` command
belongs to the in-memory history; it is not saved in the file.

## Object clipboard (#105)

`clipboard::{encode_objects, decode_objects}` reuses `NodeRecord` and the
conversions of the `.stf`, without touching the file format. The transport is
a text starting with `StokesForge Objects` then a line break, followed by
a MessagePack body encoded in hexadecimal. It carries no version number:
the instances must run the same version of the software.

The body contains an opaque origin and a list of objects, each in pre-order
with its descendants. Each object read is validated as a standalone tree,
with the same identifier bounds and the same containment rules as the
file. Values and metadata are kept, notably NaNs bit for bit,
mixed cells and import provenance. The source identifiers describe
only the structure of the transport: they are replaced on insertion.
The origin tells the current project from another one: external graphs
carry their data and replace all their references (#107).
It changes after a load or a new project; it is not persisted.

The dependencies of each graph are carried as a standalone workbook
subtree in `graph_data`, validated by the same reader as the
objects. `WindowMeta.hidden` (default `false`, in the window records) saves
the hiding of the data
embedded in the `.stf` and the clipboard. Broken references are
replaced by reserved identifiers with no node in the destination,
never reused, including after save/reload. The text
transport is limited to `MAX_OBJECT_CLIPBOARD_BYTES` (64 MiB).

## Analysis calculations (#181)

`FileBody::calculations` (`#[serde(default)]`, placed before `window_geometries` and
`save_counter`) carries the calculations of `Tree::calculations()`: one
`CalculationRecord` per calculation, in `crates/stokesforge-persistence/src/calculations.rs`.

- The **operation** goes through the file as a generic tree
  (`stokesforge_analysis::tree::Tree`, written as `rmpv::Value`): a new setting or
  operation does not change the schema; absent optional field (booleans, lists,
  ranges) = default, unknown field ignored, essential field (`op`, `under`,
  `shift_initial`, `center`…) mandatory: its absence drops the calculation. Non-finite
  numbers are not written (`null`): the interface therefore accepts none.
- Series, annex and outputs reference columns by raw `NodeId`; the result
  values (`NaN` included) and the warnings are written flat.
- Staleness: `manual` and `input_missing` are kept; a `Failed(_)` is written
  `manual` (the error is not persisted: on opening an automatic calculation is
  recomputed and finds its error again, a manual calculation stays stale without a message).
  **Since A1 (#316), opening no longer recomputes any calculation** (see
  "Input fingerprint" below): it stays stale (`manual`) with the
  values of the file until "Recalculate".
- Formulas (#321): `formula_parts` — list of fragments `Text(texte)` /
  `Column(identifiant)`, the identifier bounded on reading like any identifier
  (`MAX_NODE_ID`, invariant 7). An identifier that designates no column of the
  sheet (forged file, vanished column) loads and displays as `#REF`
  (invariant 10). The old key `formula` (letters) is no longer read (change made
  before V1, when the format did not have to stay compatible): the column
  loads with its values and without a formula. The columns of **another
  sheet** (#403) are carried by an additive side field, see "Formulas that read
  another sheet" below.
- Input fingerprint (A1, #316): each calculation writes `inputs_digest`, a
  fingerprint **of the content** of its input columns (`Calculation::inputs_digest`,
  `stokesforge-core/src/calc.rs`: type + values, little-endian `f64::to_bits`,
  texts preceded by their length, FNV-1a written by hand — the algorithm is
  frozen, it is in files —, never a column version or a `NodeId`).
  On reading, **on the values of the file, before any formula recalculation**,
  `mark_changed_inputs` compares it with the content read back: if different, the calculation is
  marked `Manual` (stale, "Recalculate" button), its values stay those
  of the file. Field absent (old file), or input missing at writing:
  nothing is compared, the calculation is believed as is (invariant 10: degrade to
  "stale", never to failure). A file edited by hand in a column
  that no calculation reads is, for its part, not rechecked.
- Tolerant reading (invariant 10): a calculation whose operation is unreadable
  (shape, or `Operation::validate` failing: a hand-written `NaN`, #291),
  or one of whose identifiers exceeds `MAX_NODE_ID`, is **dropped** without failure — its
  columns stay ordinary columns. The shape is rechecked on reading
  by the single rule of core (`validate_calculation_shape`, also called by
  `CalculationDraft::validate`): 1 to `MAX_CALCULATION_SERIES` series, outputs
  on an existing series, empty results or one per series (#309). An unknown
  warning is ignored.
  The gap is no longer silent (#278): `load_with_report` returns a `LoadReport`
  (`discarded_calculations`: id from the file, operation family if it can be read),
  which the session passes on (`SessionHandle::load_with_report`) and which `AppState`
  shows as a warning (`status-load-discarded`, see below: a single
  message counts calculations and traces). The unreadable
  record is **not kept** (it cannot be rebuilt): it would disappear
  on the next save, hence the confirmation described below (#309). Two
  calculations with the same identifier in a file: the **first** is kept, the
  second is counted among the dropped (`records_to_calculations`, and the name
  table of `records_to_corrections`). Upstream, `Project::add_calculation`/`update_calculation`
  refuse through `Operation::validate` any operation that would not read back (non-finite
  number), so that such a record is not written.
- The output columns are normal columns of the workbook: the file keeps
  their values, no recalculation is done on opening, for a manual calculation as
  for an automatic one (A1, #316); only formula columns are recomputed.
- A copy of objects (#105) does not carry the calculations: the copied columns
  become ordinary.

## What reading ruled out: say, warn, confirm (#309)

- **Single message**: `discarded_calculations_text` (`stokesforge-app-state`)
  counts dropped calculations **and** traces in a single status bar sentence
  ("2 calculations and 1 correction record were discarded from the project
  (#3, #4, #7)", keys `status-load-discarded*`); at most five identifiers then
  "…", the count stays exact. Same text at startup (`mark_loaded`) and in the
  File menu (`load`).
- **CLI**: `stokesforge-cli run --project` reads through `load_with_report`; a
  file with gaps writes `warning: … discarded` (English) to stderr, then the
  script runs (exit code 0). Neither an error nor a question.
- **Confirmation on saving**: `AppState` keeps the source path of a
  load that dropped something (`discarded_source`, set by
  `mark_loaded` and `load`). Saving **to that path** goes through the window
  "Replace File" (`Action::ConfirmDiscardedSave`,
  `pending_discarded_save`, catalog `docs/windows.md`): waiting is not
  a failure (no alert, `after_save` kept). Accepting writes (and clears the
  marker: the question does not come back); Cancel writes nothing, forgets the pending
  gesture and restores the path of a Save As. No question for
  Save As to another path, for a clean file, for the CLI and
  scripts, nor after a successful save; `new_project` and another
  load clear the marker. A Save As that returns to the source
  asks again as long as the gaps are not saved.

## Final data corrections (#212)

`FileBody::correction_traces` (`#[serde(default)]`) carries separately the
`CorrectionRecord`s of the tree: operation, source series, optional reference
and results. The transport reuses the encoding of the operations/results of
calculations, but recreates no active calculation or read-only column on reading.
An old file reads without traces; an unknown operation or an out-of-bounds
identifier, an invalid shape or an operation that is not a correction
makes only its trace dropped, **counted** in `LoadReport::discarded_corrections`
(#309). `main` passes the startup report to `AppState::mark_loaded`. The corrected values stay
in the ordinary columns. The counter resumes beyond the identifiers of the
traces, even if `next_id_hint` is too low. Column copies do not carry
these traces, just as they do not carry the calculations. The replaced
columns are written in `originals`, named pairs
`OriginalRecord { column, copy }` of the `CorrectionTraceRecord` (dedicated type of the
field, #323); the copy lives in
the hidden workbook of analysis copies (#248), an ordinary `hidden` workbook
marked by its window comment.

## Working path and "saved" marker (#315)

On the `AppState` side (not in the format): the "saved" marker (`saved_revision`,
which makes the "•" disappear from the title and dispenses with the "save?" question)
is set only by a **real load** (`load`, `open_project`, or
`AppState::mark_loaded` called by the binary after `stokesforge-app <chemin>`).
It is never deduced from the existence of a file at the path: otherwise a `demo.stf`
in the current folder would pass for the project and Ctrl+S would overwrite it without the check
of saving. Without an argument, the in-memory demo (`STOKESFORGE_DEMO=1`) has no path; the first-opening one is opened from `demo.stf` in the configuration folder (#333).

- `Action::SaveAs { path }` replaces the path then saves; on failure the
  previous path is **restored** (after `save`), so that the next Ctrl+S
  does not write on the file that just failed.
- No saving while a script is running: `save` refuses
  (`error-save-script-running`) and abandons the pending gesture; the button and the
  menu are disabled.
## Backup copies (#317)

The format does not change: a backup copy is an ordinary `.stf`, written by
`SessionHandle::save` (so through temporary file and rename) in `recovery/` of the
data folder (or `<STOKESFORGE_CONFIG_DIR>/recovery` when the variable is set,
#332), next to a `.json` card (original path, time) and a `.lock` lock
that do not belong to the format. It never goes through the "saved" marker:
neither `saved_revision` nor working path. While an undoable action is open
(Graph Properties, a shape drag, a macro of another client) the copy waits
silently and is retried every 5 s; a session refusal `MacroOpen` counts as
busy, the `.json` card is written only after a successful save. Offered at the next startup
only if it is newer than its `.stf`. Details:
`docs/application/project-and-import.md`, `stokesforge-app-state/src/recovery.rs`.

## Folders in manual order (#425)

`FileBody::manual_order_folders` (`#[serde(default)]`, placed after `transposes` and
before `window_geometries`) lists the raw identifiers of the folders the Project Manager
shows in model order (`Tree::manual_order_folders()`). Every other folder, the root
included, is shown sorted; a file without the field opens all automatic, which is how
every file written before #425 opens. It is a view setting carried by the tree (it travels
with snapshots and undo) and read by no formula (invariant 11).

Tolerant reading (invariant 10): an identifier beyond `MAX_NODE_ID` refuses the file
like the other raw identifier tables (`check_node_id`); a key that is a column, a window or
no node at all is dropped alone (`Tree::with_manual_order`). Written: only existing folders.
Additive, so `FORMAT_VERSION` stays 1 and the witness `tests/witnesses/v1/project.stf` was
regenerated (a folder `Hand-ordered`). An older version that opens and saves the file
again loses the manual orders: the folders come back sorted. The object clipboard text carries them too
(`ClipboardRecord::manual_folders`, `#[serde(default)]`: per copied object, the folders that were manual): Copy + Paste and Duplicate give a copy whose manual folders, nested ones included, are manual with the same child order, and automatic folders stay automatic. The paste sets the flags with `Command::SetFolderOrder` inside the same macro (one Ctrl+Z). A text without the field, or a version that ignores it, pastes automatic folders.

## Linked transposed sheets (#253)

`FileBody::transposes` (`#[serde(default)]`, placed after `correction_traces` and
before `window_geometries`) carries the links of `Tree::transposes()`: one
`TransposeRecord` per transposed sheet (`crates/stokesforge-persistence/src/transposes.rs`) —
the sheet, its source, the x' column, its fingerprint, the requested rows
(row, column, fingerprint) and the columns of the source as the link
read them (column, version, x' in bits). "Stale" and "modified" are **not**
written: they are derived on reading, hence the importance of the column versions
(written by the file) and of the content fingerprints (FNV-1a written in hard code, stable
from one Rust version to another).

`TransposeRecord::follow_value` and `TransposedRowRecord::value` (#784, the X
value a column follows, in bits) are `#[serde(default)]` and written only when
set, with `TransposeRecord::x_inputs` (the X columns read). **A file holding at
least one `value` is written in format 2**, every other file in format 1, byte
for byte as before (`FileBody::format_version`, also used by the graph payload):
an older version would follow such a column by row number and show another
wavelength, so it must refuse the file, and only that one. Format 2 is format 1
plus these additive fields, so there is no `schema/v1.rs` nor migration. The
object clipboard carries no version: an older version that receives a copy
follows the row numbers. Witnesses: `tests/witnesses/v2/project.stf`; v1 as
before.

`TransposeRecord::auto_recalc` (#463, the "Recalculate automatically" box) is an
additive `#[serde(default)]` field: **absent means unchecked**, so a file written
before the box opens with its sheets as the snapshots they were, and
`FORMAT_VERSION` stays 1. A 1.0 that opens and saves such a file again loses the
field: the box is unchecked when reopened later, no number is lost
(CHANGELOG).

On load, the first recalculation pass recomputes the formula columns, and a
column that gets the same type and values keeps its version (#439: the pass
writes nothing then). A link that was up to date in the file therefore stays so
through that pass, and through every later one; a link stale in the file, or
over a formula column whose values really change on load, is stale. There is no
trust step any more (it was `Project::trust_loaded_transposes`, #430).

Tolerant reading (invariant 10): a link whose sheet or source is not
a sheet of the tree, or one of whose identifiers exceeds `MAX_NODE_ID`, is dropped alone;
the sheet stays, ordinary. A column identifier that no longer exists is accepted
(the column may have been deleted): the link recreates it on refresh. The object
clipboard carries a link only when both its ends are inside the copied roots
(#391, `docs/data-model.md`); otherwise the copy is ordinary. Additive field: it
does not change the version number of the format.

## Legend text source: additive fields (#499)

`LegendSpecRecord` gained `text_from` (the key of a `LegendTextFrom`, `String`),
`text_template` (`String`) and `text_row_column` (`Option<u64>`), all
`#[serde(default)]`. **`FORMAT_VERSION` did not move**: a file without the
fields reads as today's text (long name, then short name), and the default
source is written as an empty `text_from`, so a graph that never touched the
setting is byte-identical to before. A key written by a newer version becomes
`LegendTextFrom::Unknown(key)`: read as the long name, written back as it was
(invariant 10). An older reader that saves the file again drops the three
fields without a message. Witness `tests/witnesses/v1/project.stf`
regenerated with a custom template and a row column on one legend and a
list choice on the other; unit tests in `schema.rs`
(`a_legend_without_text_settings_reads_as_the_default`).

## Legend box: additive fields (#507)

`LegendSpecRecord` gained, all `#[serde(default)]` and **not written when
default** (a file that never touched them stays byte-identical):
`frame_hidden` (stored as « hidden » because a `#[serde(default)]` bool reads
`false` on an older file, whose legend has its frame), `frame_color` (empty =
automatic ink), `frame_width` (`Option<f64>` points, `None` = 1),
`background` (empty = automatic, else `#RRGGBB[AA]`), `columns` (absent = 1,
default fn, 0 from a damaged file reads as 1), `row_gap`, `column_gap` and
`swatch_length` (`Option<f64>` points, `None` = 4 / 12 / 26). The reader of
the model clamps every length (`LegendSpec::*_pt`), so a hand-edited file
cannot ask for an absurd box. **A new graph is created without a frame**
(`LegendSpec::frame = false` in every creation path); `LegendSpec::default()`
keeps the frame, which is what an older record reads as. The colour bar's own font
(#614) is stored in the bar record under **`text_font`** (a `TextFontRecord`,
`#[serde(default, skip_serializing_if = "TextFontRecord::is_default")]`): a
default bar writes nothing, so the v1 witness stays byte-identical and
`FORMAT_VERSION` did not move. The key `font`, which a pre-release build wrote
with another meaning, is ignored on reading. An older version that saves the
file again drops `text_font` without a message. `TextFontRecord::bold` /
`italic` (#756, legend `font` and bar `text_font`) are written only when set
(`skip_serializing_if`), so `FORMAT_VERSION` did not move; an older version
drops them when it saves. Witness `tests/witnesses/v1/project.stf`
regenerated with every box setting non-default; unit tests in `schema.rs`
(`a_legend_without_box_settings_reads_as_the_default`,
`the_legend_box_round_trips_and_a_default_one_writes_nothing`).

## One legend per plot: additive field and conversion (#775)

`LegendSpecRecord` gained `whole_figure` (`#[serde(default,
skip_serializing_if = "is_false")]`). **`FORMAT_VERSION` did not move.** An
older version that saves the file again drops it.

Axis layers had legends of their own: `record_to_plot_spec` (projects, clipboard
and OLE payloads, themes) ends with `PlotSpec::merge_axis_legends`. Per plot, if
the ordinary layer's legend is hidden and an axis layer's is shown with curves,
the latter moves to the ordinary layer and the curves no shown legend listed get
`show_in_legend` off, so the same lines remain; otherwise the ordinary one is
kept. A moved legend loses its `legacy_anchor` (a file from before #663: data of
the axis layer, meaningless on the plot's ranges) and takes its corner
`position`; an `offset` stays, being counted from the same plot frame. Axis legends end hidden; their other fields stay (a colour bar of that
layer follows their font). The conversion is part of reading: no history entry.

Witnesses: `tests/witnesses/v1` regenerated with a whole-figure legend (without
the retired matrix, so `old_matrix` now skips the current witnesses);
`v1-before-plot-legend/project.stf` is the previous one and
`v1-before-plot-legend/axis-legend.stf` a file with only an axis legend shown.

## Fixed texts and shapes: additive field (#775)

`AnnotationSpecRecord` and `ShapeSpecRecord` gained `frame_corner`
(`#[serde(default, skip_serializing_if = "Option::is_none")]`): the corner the
coordinates are counted from, in points, absent when the object moves with the
data. **`FORMAT_VERSION` did not move.** An older version reads such an object at
data coordinates equal to those points, and drops the field when it saves.

Witnesses: `tests/witnesses/v1` regenerated with a fixed text and a fixed shape;
`v1-before-fixed-objects` is the previous one.

## Colour bar: additive field (#499, step C)

`PanelSpecRecord` gained `color_bar` (`Option<ColorBarRecord>`),
`#[serde(default)]`: segments (group, optional typed ends, break label),
`chain`, the value source, scale, orientation, position, anchor, ticks, title
`visible` and the strip
`length` / `thickness` in points (`Option<f64>`, `None` = automatic, not
written, set by pulling a resize handle of a bar inside the frame; the witness
holds both). **`FORMAT_VERSION` did not move**: a file without it has no bar
and its curves keep their stored colors. Every choice is a stored key; a
default is written as an empty string and an unknown key (newer version)
becomes `Unknown(key)`, read as the default and written back as it was
(invariant 10). The colour of a curve on a bar is never stored: it is computed
at each draw (`stokesforge-render::color_bar`). An older reader that saves the
file again drops the bar without a message. Witness
`tests/witnesses/v1/project.stf` regenerated with a two-segment chained bar;
unit test `a_color_bar_round_trips_and_keeps_unknown_choices` in `convert.rs`.

## The graph of a document: additive field (#577)

`FileBody` gained `document_graph` (`Option<u64>`, the raw identifier of a
graph), `#[serde(default, skip_serializing_if = "Option::is_none")]`, placed
before `window_geometries` and `save_counter`. It says which graph a document of
another program (an OLE object in Impress, Word...) shows, because the "edit
this object" mode sends the whole project back and the first graph in project
order is then not always the one the document shows.

- **Written only by a graph payload**: Copy Graph with Data and Include data
  (`graph_payload::build_graph`: the graph of the figure) and the updates of the
  mode (`graph_payload::build_project`: the original graph, whatever the user
  added). An ordinary `.stf` never writes it, so its bytes do not change
  (Save As from the window of an edited object is an ordinary `.stf`); the test
  `an_ordinary_save_does_not_write_the_mark` holds it.
- **One reading**: `graph_payload::decode_document` gives the graph of a decoded
  payload: the one the field names if it is a graph, else the first graph in
  project order (invariant 10: a mark that names nothing degrades, it does not
  fail). File ▸ Open of an image, the edit mode, and the Office integrations
  (#578, #579) all call it. The fallback serves reading only: a graph the user
  deleted refuses the update, it is never replaced by another one.
- `PAYLOAD_VERSION` and `FORMAT_VERSION` did not move; an older reader that
  saves the file again drops the field without a message, and shows the first
  graph. The witnesses `tests/witnesses/v1/*` are untouched and still read; the
  new witness is `tests/document_graph.rs`.

## Axis title: one text, folded at load (#506)

The axis title is one free text. `AxisSpecRecord` keeps its `label` and `unit`
fields (no version change: a file written by this version still opens in v1.1).
Writing puts the label and an always empty unit. **Reading folds** a non-empty
unit into the label with the rule of `AxisSpec::display_label`: `Abs` + `a.u.`
reads `Abs (a.u.)`, a unit alone reads `(s)`, and the unit of the loaded axis is
empty. An empty title stays empty: nothing is filled at load, so an old graph
keeps its look. Tests: `convert.rs` and `tests/witness_files.rs`.

## Right axis layers: conversion at load (#769)

An older graph could draw a second Y scale inside an ordinary layer: a series,
shape, free text or moved text with `axis: Right`. Reading a graph turns it into
a right axis layer (`src/right_axis.rs`, a pure function on the records, applied
to graph nodes, hence also to graph payloads and OLE objects). No field, variant
or version number changes: the `axis` fields stay, and a converted graph is
saved with `Left` everywhere, so 1.2 opens it.

| Old content | Read as |
|---|---|
| ordinary layer with a `Right` series | a right axis layer (`y_right`, not `x_top`) inserted just after it, with its `Right` series, shapes and free texts in order |
| its `right` axis | the `left` axis of the new layer, whole (title and its anchor, range, scale, ticks, fonts, colours, reference lines, `visible`), without mirror nor grid; the base gets a default `right` axis |
| its legend | a hidden legend on the new layer with the same "Text from" rules |
| a group with members on both sides | two groups with the same name and gradient; the colour bar is copied to the new layer with the moved segments; ends left automatic (before 1.2) then follow each side's own curves |
| a group wholly on the right | moves with its segment; a base bar left without segment goes |
| curves without a stored colour source (before #635) | the source is settled from the old rank before the curves change rank |
| a moved right axis title stored with `axis: Left` | `y` converted from the left scale to the same height on the right one when both have a written range; else dropped, the title goes back to its place |
| ordinary layer without a `Right` series | every `Right` shape, text and anchor reads `Left`, where it was drawn; its `right` axis is untouched |
| overlaid layer, theme (`themes.rs`) | every side reads `Left`; a theme is never split, it counts its layers |

A cell may end with more than `MAX_OVERLAYS` layers; all are kept. Nothing in
the file names a layer by its rank, so inserting one remaps nothing. The
witness from before is `tests/witnesses/v1-before-right-axis-layers/`.

## Project themes: additive field (#540)

`FileBody::project_themes` (`Vec<ThemeRecord>`, `#[serde(default)]`, placed before
`window_geometries` and `save_counter`): the graph themes of the project
(`Tree::project_themes`, `stokesforge_plot::GraphTheme`), in order. A theme is
`{ name, parts, id, origin, style }` (older files also carry `colors_only`, still read and no longer written; `parts` and `id`: see "Theme parts and
the graph's theme link", #635) where `style` is a `PlotSpecRecord`, exactly the
record of a graph spec (`themes.rs`, the same module offers `encode_theme`,
`decode_theme`, `encode_themes`, `decode_themes` for the themes of the user's
machine). **`FORMAT_VERSION` did not move.** A file without the field reads with
no theme; an older reader ignores it and drops it at its next save.

Read degrades (invariant 10): each theme is decoded on its own, so one the reader
cannot decode (a newer variant, a wrong type, an out-of-range layer) is dropped
alone and the project opens; a nameless theme is dropped, a later theme whose
name repeats an earlier one of the **same origin** (case ignored, #649) is dropped, a name is cut at
`MAX_THEME_NAME_CHARS`, the list at `MAX_THEMES`. Witnesses:
`tests/witnesses/v1/project.stf` regenerated with two themes;
`tests/witnesses/v1-before-themes/project.stf` is the previous bytes, frozen,
read back with no theme (`witness_files.rs`); `b3_hostile_project_themes`,
`b13_project_themes_are_bounded`.

## Theme parts and the graph's theme link: additive fields (#635)

A theme is a list of chosen **parts**, not a photograph of a graph (Colours,
Fonts, Axes, Legend, Curves, Size: `stokesforge_plot::ThemePart`). All fields are
additive and `#[serde(default)]`: **`FORMAT_VERSION` did not move.**

| Record | Field | Meaning |
|---|---|---|
| `ThemeRecord` | `parts` | the sum of `ThemePart::bit` (Colours 1, Fonts 2, Axes 4, Legend 8, Curves 16, Size 32; **frozen**). Always written. |
| `ThemeRecord` | `id` | the id the project allocated (`Project::set_project_themes`, invariant 7); written when the theme has one. |
| `ThemeRecord` | `origin` | where the copy comes from (#649): 1 Default, 2 User (**frozen**); nothing is written for a copy of no known origin (File), and an absent or unknown number reads as File (invariant 10). |
| `PlotSpecRecord` | `theme` | the id of the project theme the graph follows; written only when set. A theme record's own style never carries one (`GraphTheme::capture` clears it). |
| `SeriesSpecRecord` | `color_source` | `CurveColorSource::code`: 0 Automatic, 1 FromTheme, 2 Picked. Always written, because the colour alone cannot say (a dark-palette curve is Automatic). |

Why the source is stored: the concrete colour is always in the line and the
markers (#634), and the source says whether a theme may recolour it. Applying a
theme **with** Curves marks the curves it styled FromTheme; one **without**
Curves releases FromTheme curves and recolours Automatic ones with the automatic
palette of the (new) background (`DEFAULT_PALETTE` on light, `DARK_PALETTE` on
dark), and leaves Picked ones.

**Reading rules for older files** (invariant 12):

- a theme record without `parts` sets `{Colours}` if it carries `colors_only` (the form older versions gave Light and Dark; the flag is read and no longer written, such a theme sets Colours alone), else Colours,
  Fonts, Axes, Legend and Size (everything but the curves: an older theme is
  never read as setting curves);
- a theme record without `id` (and a repeated or zero id) gets a fresh id when
  the project is built from the file (`Project::from_tree`); the first theme to
  carry an id keeps it, and the allocator resumes beyond every theme id;
- a series record without `color_source` reads Automatic when its line colour is
  the default palette colour of its rank in the layer (`palette_color(rank)`),
  else Picked; a number this reader does not know reads Picked;
- a graph without `theme` follows no theme.

Read degrades (invariant 10): `parts` bits of a part this reader does not know
(a later version) are dropped, a number out of range is masked, never a failure;
a link to an id no theme carries reads as no theme and the file opens (the id
stays in the spec, a theme stored later never takes it: ids are never reissued).
A reader of this format that saves the file again after version 1.2 drops the
four fields without a message. Witnesses: `tests/witnesses/v1/project.stf`
regenerated (two themes with parts, the graph `Fig1` following the first, a
Picked and a FromTheme curve); `tests/witnesses/v1-before-theme-parts/project.stf`
is the previous bytes, frozen, read back with the legacy rules
(`witness_files.rs`); `b3_hostile_theme_parts_ids_and_links`,
`b3_a_dangling_theme_link_opens_as_no_theme`,
`b13_project_theme_ids_are_unique_and_never_reissued`.

## Theme origin: additive field (#649)

`ThemeRecord::origin` (`Option<u8>`, `#[serde(default)]`, written only when set):
the origin of a project theme (`stokesforge_plot::ThemeOrigin`), 1 for a copy of
a Default (software) theme, 2 for a copy of one of the user's themes; the codes
are **frozen**. Nothing is written for File (a theme made in the file, or read
from an older file), and an absent or unknown code reads as File (invariant 10).
**`FORMAT_VERSION` did not move.** Why: two copies of one name, one per origin,
coexist in a file (the Default "Light" and the user's "Light"), so applying one
never changes the graphs that follow the other. The theme names are unique
**per origin**: a repeat of the same origin and name is dropped when read
(`bounded_themes`) and refused by `Project::set_project_themes`
(`CoreError::DuplicateName`). A theme of the user's own machine file
(`user_themes.json`) never carries an origin (the codec writes none for File).

An older reader ignores the field and drops it at its next save, and its
`bounded_themes` keeps only the **first** of two copies that share a name: the
graphs that followed the dropped copy read « No theme » (their look is kept).
Witnesses: `tests/witnesses/v1/project.stf` regenerated (Default, User, and a
third theme sharing the name of the first from another origin);
`tests/witnesses/v1-before-theme-origin/project.stf` is the previous bytes,
frozen, read back with every theme as File (`witness_files.rs`);
`b3_hostile_theme_origin_codes_read_as_file`,
`b13_project_themes_of_one_name_coexist_across_origins`.

## Extension notes: additive field (#616)

`KindRecord::Column::extension_notes` (extension name to setting name to value,
`#[serde(default)]`, written only when non-empty, like `formula_remote`): the
notes an extension keeps about a column (`ColumnMeta::extension_notes`). A value
is a plain MessagePack number or string (`NoteValueRecord`). **`FORMAT_VERSION`
did not move.** A file without the field reads with no notes; an older reader
ignores it and drops it at its next save.

Read degrades (invariant 10): a value of a kind this reader does not know (a
later version) is dropped alone, never the column or the file, and an extension
left with no value disappears; a number is loaded as it is, even a NaN (only the
request of an extension refuses a non-finite one). Witnesses:
`tests/witnesses/v1/project.stf` regenerated with two entries on one column;
`tests/witnesses/v1-before-extension-notes/project.stf` is the previous bytes,
frozen, read back with no notes (`witness_files.rs`); `tests/extension_notes.rs`.

**`stokesforge:only-read` (#767)** is an entry the application adds, as the
number 1, to the notes of a column the run only read and never wrote. Both a
source and a result carry notes, and only a result may stand for a curve
plotted in its place. It is not a user setting: no widget gets its value. A file
without it opens normally; a source annotated before the mark existed keeps its
unmarked notes and is never marked later.

## Script Settings: additive node kind (#548)

`KindRecord::ScriptSettings { hidden, label, comment, text }` (and its strict
mirror `KindRecordKnown::ScriptSettings`), the twin of `Note`: a raw TOML text
that scripts read (`NodeKind::ScriptSettings`). The text is an **opaque
string** at the format level: no parsing at load or save, nothing normalised
(CRLF, control characters and Unicode come back byte for byte; only the
commands write LF, #571). **`FORMAT_VERSION`
did not move.** Same shape as the Mixed precedent below: an older reader does
not know the variant, its strict decoding fails, `unknown.rs` keeps the node as
`KindRecord::Unknown` and a re-save gives it back unchanged (invariant 10), so
it loses only that node, never the file. Witnesses:
`tests/witnesses/v1/project.stf` regenerated with a `Settings1` node;
`tests/witnesses/v1-before-script-settings/project.stf` is the previous bytes,
frozen, read back with none (`witness_files.rs`); the disk and clipboard round
trip in `clipboard.rs`; `b3_hostile_script_settings_text_is_kept_as_written`,
and the b14 sweep plays `AddScriptSettings` / `SetScriptSettingsText`.

## The user's themes file (#539)

The graph themes kept on this machine (offered in every project) are not in a
`.stf`: they live in `user_themes.json` of the configuration folder, written by
`stokesforge-app-state::user_themes`. The file has its **own** `version`
(`2` since #649), independent of the `.stf` version. A theme is stored as the record of
`stokesforge_persistence::encode_theme` (the same record as a project theme,
#540), in hexadecimal, so the codec stays the only reader of theme bytes:

```json
{ "version": 2, "next_id": 4,
  "themes": [ { "id": 3, "data": "<hex>" } ],
  "uses":   { "builtin:dark": 2, "user:3": 5, "project:fig a": 1 } }
```

- `id`: stable, never reused, survives renaming. Names are unique ignoring case
  and spaces (`same_theme_name`) **inside the file**; a user theme may carry the
  name of a built-in (#649: the user's "Light" next to the Default one).
- **Built-ins never change (#649).** Version 1 stored an edited built-in as an
  `overrides` entry by its stable key (`light`, `dark`, `presentation`,
  `article`, `presentation-dark`, and the keys of the six built-ins removed by
  #649: `publication`, `publication-wide`, `fit-residuals`, `kinetics`,
  `side-by-side`, `color-map`). Reading a version 1 file **migrates** every
  override into a user theme (new id, the built-in's English name, "Name 2" when
  taken; the removed ones under their old English names), moves the use count
  of `builtin:<key>` to `user:<id>`, and **rewrites the file at version 2
  without `overrides`**. An older build, which knows only version 1, then reads
  the file as read-only instead of erasing the user's "Light" or "Article". A
  default theme that named an edited built-in (`new_graph_theme` =
  `builtin:light`) is pointed at the migrated user theme when the state is
  built. Nothing is lost.
- `uses`: use counts on this machine, by `builtin:<key>`, `user:<id>` or
  `project:<name>` (a project theme is keyed by its trimmed, lowercased name
  only: a path would lose the count when the file moves). At most 500 project
  counts are kept, the least used forgotten first. The keys of the removed
  built-ins are dropped.
- A missing, oversized (> 64 MiB), unreadable or corrupt file reads as an empty
  library; a theme whose record does not decode is dropped alone; at most 200
  themes. The first write replaces a corrupt file.
- **A newer `version` is neither read nor overwritten**: empty library,
  read-only for the session (`UserThemes::read_only`), every write refused.
- Writes are atomic (temporary file, rename). None of it is in the history.

The default theme of new graphs is `new_graph_theme` in `preferences.json` (a
`builtin:` or `user:` key, `null` for none, which reads Work since #649; a deleted theme reads as none). It
is applied by `AppState::with_new_graph_defaults` through the theme engine with
every family but Texts and Axis ranges; graphs made by scripts do not take it.

## Graph-level text and axes colours: additive fields (#550)

`PlotSpecRecord` gains `text_color` and `axes_color` (`#[serde(default,
skip_serializing_if = "String::is_empty")]`): empty = automatic, not written
when empty, so a file without them is byte-identical to before and reads back
empty. They are also part of a theme's style (same record). **`FORMAT_VERSION`
did not move.** A 1.1 reader that saves the file again drops them without a
message. Witness `tests/witnesses/v1/project.stf` regenerated with non-default
values (`v1-before-themes` still reads back).

## The base of a graph: additive field (#634)

No purely automatic value stays in the file. `PlotSpecRecord` gains `base`
(`GraphBaseRecord`), `#[serde(default, skip_serializing_if = "Option::is_none")]`:
absent = no base, not written when absent, so a file without it is
byte-identical to before. The record holds the four built-in text sizes
(graph title, layer title, axis title, label), the font family (the embedded
default's name), the four legend metrics and the legend margin (`legend_margin`, #663: `#[serde(default = ...)]` reading 8, never 0, for a base written before), the tick marks **in pixels** (major
length, minor length, thickness), the colour-bar strip thickness, and the
automatic ink with the background it was computed for (`ink`,
`ink_background`; the four automatic colours title / text / axes / tick are
all this one ink). A graph with no base is drawn with today's rules (the
pixels of the previous version, no family) and is given its base at creation
(`AppState::with_fixed_frames`, `pyst`'s `bridge::freeze_ranges`) and at
opening for an old file (the load normaliser, `frame_sizes::freeze_loaded_graphs`,
which marks the project modified like the ranges of #529): `pipeline::freeze_base`.
Three levels decide what is drawn: a value set by hand, then the graph-level
setting (`text_font`, `text_scale`, `text_color`, `axes_color`), then the base,
then (no base) the constant. A base family equal to the embedded default (`GraphBase::DEFAULT_FAMILY`, exact match after trim) reads as no family, so a base of `GraphBase::current()` draws exactly like no base (#740). A text on Auto keeps following the graph scale;
only the size it started from is read from the base. The stored ink applies
only while the graph's background is the one it was computed for; when the user
changes the background, the live rule applies and the next command rewrites the
base ink. Consequence of pixel ticks: resizing a graph no longer rescales its
tick marks. Hostile numbers (NaN, 1e30, negative) and unreadable colours are
bounded on reading (`GraphBase::sanitized`, invariant 10). **Applying a theme
replaces the base group by group** behind the families ticked (text sizes and
family with Title fonts, ticks with Axes, legend metrics with Legend, strip
thickness with Colour bar, ink with Background); Light and Dark bring the
current software base; values set by hand are untouched
(`theme_family::every_field_has_a_family` classes every `GraphBase` field).
Written like the axis ranges (data-dependent: never during a recalculation):
the ends of a colour-bar segment and the width of bars (`bar_width`). The place
of the legend is **not** written (#663): an automatic legend is laid out at its
corner, `legend_margin` pixels from the plot area, at every draw. A legend
record of an older file flagged `anchor_auto` (the centre the software froze,
#634) is still read but becomes *no anchor*; it is never written again, and a
dragged anchor (no flag) is kept until it is converted (below). Witness
`v1-before-legend-margin` (its base has no margin, its legend an automatic
place); `FORMAT_VERSION` did not move.

**Dragged legend (#663).** `LegendSpecRecord` gains `offset` (corner, `x`, `y`:
figure pixels from the nearest corner of the plot area, positive inward;
`#[serde(default, skip_serializing_if = "Option::is_none")]`, so a file with
no dragged legend is byte-identical). The key `anchor` keeps its name and is read
into `LegendSpec::legacy_anchor`: it is converted into an offset when the graph
is opened (`freeze_auto_ranges`, same look within a pixel) and cleared, so the
application writes it only for a hidden legend not converted yet. A version
before #663 reading a new file ignores `offset` (legend at its Position
corner). Witness `tests/witnesses/v1/project.stf` regenerated (panel B holds an
offset, panel A keeps its legacy anchor); `v1-before-legend-offset` is the file
before the field (reads back with no offset). `FORMAT_VERSION` did not move.
Not written: the figure margins (Left / Top stay
computed), the graph and layer title anchors, the colour-bar anchor, the minor
tick count (a step-dependent Auto per axis). **`FORMAT_VERSION` did not
move.** A 1.2 reader that saves the file again drops the base without a
message. Witness `tests/witnesses/v1/project.stf` regenerated with a base off
the constants (`v1-before-graph-base` still reads back, `graph-payload-v1` too).

## Graph payload (#576)

The data a copied figure carries inside its SVG bytes (a PNG only when written
by a version before #688, read until 2.0.0)
(`src/graph_payload.rs`). It lives in documents for years, so invariant 12
covers it. Written by Copy Graph with Data and by Export Graph with Include
data, into an SVG only (#688); read back by File ▸ Open and by a drop (`application/graph.md`).

```text
envelope  "SFGP" | PAYLOAD_VERSION u32 LE (1) | a complete .stf
SVG       <metadata id="stokesforge-graph-payload">base64(envelope)</metadata>,
          first child of the root <svg>
PNG       one iTXt chunk, keyword "StokesForge Graph", uncompressed,
          text = base64(envelope), just before IEND
```

- `build(project, ids)` returns the envelope. The caller chooses the nodes
  (graph and books, none nested in another). They are copied
  (`NodeCopy::capture_all`, `insert_copies`) to the root of a new project named
  `Project`, as an external paste: what is inside the choice reads the copy; a
  column a graph reads outside travels frozen in a hidden workbook; a formula
  that reads outside shows `#REF`. Two chosen nodes with one name get a number.
- `build_graph(tree, graph, shown, limit)` is what a copied figure uses: the
  graph with `shown` as its spec (the framing of the image) and
  `Tree::books_read_by_graph`, the books the graph reads and, transitively,
  those their formulas, calculations and transposed sheets read. Hidden books
  stay hidden.
- Not carried: project themes (the graph keeps its look), saved colors, view
  tables, correction traces (as for any copy).
- `embed_svg` leaves the image as it is (`embed_png` has no writer since #688); `extract` returns the
  envelope of a file, `None` when it carries none; `decode` returns the project
  and the `LoadReport` of what was dropped (`decode_named` names the user's file
  in the errors).
- Reading back: the client decodes and hands the project to
  `SessionHandle::load_decoded`, which replaces the project like a load (same
  macro guard, history cleared, new epoch, formulas recalculated, load
  normaliser), with no view tables and no file.
- Cap: `MAX_OBJECT_CLIPBOARD_BYTES` (64 MiB) on the base64 text; `build` stops
  its serializer there (`TooLarge`).
- **Versions.** `PAYLOAD_VERSION` is the envelope's own number, the `.stf`
  inside keeps `FORMAT_VERSION` and its version rule. A newer envelope is
  `NewerVersion`; a newer `.stf` inside is `UnsupportedVersion`. Changing the
  magic, the element id, the chunk keyword or the text encoding raises
  `PAYLOAD_VERSION` and keeps the old reading.
- Witnesses: `tests/witnesses/graph-payload-v1/figure.{svg,png}`, read back by
  `tests/graph_payload.rs` (which also holds the regeneration command).
  `figure.png` is frozen since #688 (no PNG writer): `regenerate` writes the
  SVG only.

## OLE object (#610)

A graph payload inside a small OLE compound file ([MS-CFB]), the form Word,
PowerPoint, LibreOffice and OnlyOffice accept as an embedded object
(`src/ole_object.rs`, pure bytes). The objects live in documents for years, so
invariant 12 covers them: what is written below is frozen.

```text
root entry   CLSID 5A3F9C10-7B2E-4D18-9E6A-0C5F2B7D1E44
\x01CompObj  82 bytes: CLSID, user type "StokesForge Graph", ProgID "StokesForge.Graph.1"
\x01Ole      20 bytes, no link
Native       the envelope of "Graph payload (#576)", byte for byte
Preview      (only in an object the COM server saved, #579) the bytes of an enhanced metafile, the picture of the graph
```

- **On disk** a GUID is mixed-endian: the file holds `10 9C 3F 5A 2E 7B 18 4D
  9E 6A 0C 5F 2B 7D 1E 44` (`ole_object::CLSID` is the text order). The CLSID,
  the user type, the ProgID and the stream names are the identity the other
  work packages (#577, #579) register; they never change.
- `write(payload)` is deterministic: version 3, 512-byte sectors, 64-byte mini
  sectors under the 4096-byte cutoff, layout FAT, DIFAT, directory, mini FAT,
  mini stream, `Native`. Past 109 FAT sectors (about 7.1 MB) the rest of the
  FAT list goes into DIFAT sectors. A payload without `SFGP` is `Malformed`;
  one over the cap (`MAX_OBJECT_CLIPBOARD_BYTES` on the base64 text) is
  `TooLarge`. The preview image is not in the object: the document keeps it
  beside the `.bin`.
- `read(file)` reads version 3 and 4 files, including those a suite rewrote,
  and **recognises an object by its content only**: a stream named `Native`
  (any case) directly under the root, starting with `SFGP`. The CLSID, the
  ProgID and `\x01CompObj` are never required; other streams
  (`\x03ObjInfo`...) are ignored; a `Native` in a sub-storage does not count.
  It does not check the envelope version: `decode` answers `NewerVersion`.
- `Ok(None)`: not ours (not a compound file, no `Native` at the root, or one
  that does not start with `SFGP`, whatever size it declares).
  `Err(Malformed)`: a damaged **compound file** (loop, link out of range, size
  beyond the file, two `Native`, unsupported sector size), not a damaged
  StokesForge object. `TooLarge`: ours but over the cap, judged before the
  chain is walked.
- Hostile files: no recursion, every allocation bounded by the file length, a
  visited set on every chain and on the directory walk, every sibling visited
  (the order of names is not trusted), version 3 sizes read on 32 bits, a last
  sector cut short tolerated.
- **`Preview` stream (#579).** `stokesforge-ole` writes, next to `Native`, a
  root stream `Preview` holding the bytes of an enhanced metafile; the
  documents already hold their own picture beside the object, this one is what
  the server answers to `CF_ENHMETAFILE` and `CF_METAFILEPICT` and where it
  reads the size of the object back (the `rclFrame` of the EMF header, in
  HIMETRIC). It has **no version field**: its version is the fact of being an
  EMF (`picture::emf_frame` checks the header record and the " EMF" signature;
  anything else is ignored as if the stream were absent). `read` and every
  other reader ignore it, as they ignore any stream but `Native`; an object
  made elsewhere has none, and the server then answers `DV_E_FORMATETC` to the
  picture formats. Saving an object that has no preview removes the stream.
  The COM server never parses `Native`: it only checks the `SFGP` magic, and
  leaves every other stream of the storage alone.
  The EMF is made by the application, not by the server
  (`stokesforge_render_svg::document_to_emf`, `docs/rendering.md`): it reaches the
  server as the optional `update-N/preview.emf` of an update (same bound as the other
  pictures; a file that is not an EMF is ignored).
- Witnesses: `tests/witnesses/ole-object-v1/` (`object.bin` written by
  `write`; `probe.bin`, `powerpoint.bin`, `word.bin` are what the study's
  writer and PowerPoint and Word produced, their `Native` patched into an
  envelope by `tests/ole_object.rs`, which also holds the regeneration
  command).

## Office document scan (#578)

The fallback without a LibreOffice module or an OLE registration: the graphs
a `.docx`, `.pptx`, `.odt`, `.odp`, `.xlsx`, `.ods` or `.odg` carries, found
from the bytes alone (`src/office_document.rs`, pure bytes, no I/O).

- `scan(document)` returns one `Found { entry, carrier, copies, slide, payload }`
  per distinct envelope, in the order of the zip central directory. `carrier`
  is `Object` (#610) or `Picture` (#576); `entry` is the path of the first
  entry (`ppt/embeddings/oleObject1.bin`, `Object 1`...); `entry_names` lists
  the paths. Identical envelopes collapse into one row (`copies` counted, the
  object wins over the picture).
- **Recognised by content only.** Every entry is probed whatever its name or
  folder: a compound-file signature goes to `ole_object::read`, anything else
  to `graph_payload::extract` (PNG or SVG). The CLSID, the ProgID, the entry
  name and the path are never looked at: Word rewrites the `.bin`, ODF keeps
  the objects at the zip root. An entry carrying nothing is dropped.
- **Zip reader.** The `zip` crate (`default-features = false`, `deflate-flate2-zlib-rs`:
  stored and deflate, ZIP64 included, no encryption, no other method), over the
  bytes in memory. An entry whose declared size is over `MAX_ENTRY_BYTES` is
  refused before any inflate; otherwise it is read through `take(cap + 1)`, so a
  bomb declared small allocates nothing big (the crate also stops at the
  declared size). The crate reports a bad CRC at the end of the read: the bytes
  already read are kept and the entry counts as not sound.
- **Slide.** `slide` is the 1-based slide of a presentation, the lowest when the
  graph (or one of its copies) is used on several slides; `None` for Word,
  Writer, a spreadsheet, or when it cannot be told (a lookup never fails the
  scan; it is a string scan of the XML, no XML crate). `.pptx`: each
  `ppt/slides/_rels/slideK.xml.rels` lists the entries (`Target`, relative to
  `ppt/slides/`, external targets skipped) a slide uses; the slide's number is
  its **order** in `ppt/presentation.xml` (`sldId` list resolved through
  `ppt/_rels/presentation.xml.rels`), not the `K` of its file name, which is
  used only when the presentation lists no slides. `.odp`: the n-th
  `draw:page` of `content.xml` is slide n, and its `xlink:href` values
  (`./Object 1`, `Pictures/x.png`) are the entries it uses.
- **A row only for an entry proven ours.** `scan` returns `Scan { found,
  unreadable }`. An entry whose bytes were read is probed even with a bad CRC;
  it is a row when the probe finds our envelope, or a damaged one pointing to
  us (the bytes hold `SFGP` for a compound file, the #576 PNG keyword or SVG
  metadata id for a picture): then `payload` is `Err`, and a bad CRC on an
  envelope found is `Err(Malformed)`. The carrier is the probe's (`Object` for
  a compound file, `Picture` otherwise). A foreign damaged compound file or
  picture, and a foreign entry with a bad CRC, give no row.
- **Unreadable entries** (encrypted, another method, declared
  over `MAX_ENTRY_BYTES` (the cap of the clipboard plus 4 MiB), inflate
  failure) give no row: their paths are in `unreadable`, for a message such as
  "N parts could not be read" when nothing is found.
- `scan` itself is `Err(Malformed)` only when the file is not a zip or its
  central directory is damaged or truncated.
- The envelope version is not checked here: `decode` answers `NewerVersion`.


## Accepted limits (2026-10-20, after #302-#305)

Do not re-raise: import recipes stored with `"data_end":"Auto"` keep cutting (no migration); a Stop after a no-effect command ends in `Done` with no status message (no `RecalcEnd::Interrupted`).

## Axis scales Ln and Log2: additive field, older readers degrade (#656)

`AxisScaleRecord` stays `{Linear, Log}`: it has no `#[serde(other)]`, so a new
variant in it would make an older reader lose the whole graph node
(`RawVariant`). Instead `AxisSpecRecord` gains `scale_kind`
(`AxisScaleKindRecord`: `Ln`, `Log2`, and `#[serde(other)] Other`),
`#[serde(default, skip_serializing_if = "Option::is_none")]`, with no
`FORMAT_VERSION` change. The writer **always puts in `scale` the nearest value
every reader knows**: `Log` for `Ln` and `Log2`, `Linear` for any scale added
later; it writes `scale_kind` only when `scale` cannot say it (never for Linear
and Log: those files stay byte-identical). A reader that knows the kind uses it;
one that does not (`Other`, or a name this version lacks) uses `scale`.
**Rule for any future scale** (Reciprocal, Probability…): add its name to
`AxisScaleKindRecord` and write the nearest of `Linear` / `Log` in `scale`
(`Log` for a logarithmic scale, `Linear` otherwise).
An older version therefore opens an Ln or Log2 graph as a log10 axis, and a
later scale as a linear one; **saved again there, the real scale is lost**
(announced in `CHANGELOG.md`). The same record serves the graph payload of a
document (#576) and the themes, so both follow. Witnesses:
`tests/witnesses/v1-before-axis-scales`, the schema tests and battery `b19`.

### The five later scales and the offset (#656, second lot)

`AxisScaleKindRecord` gains `Reciprocal`, `OffsetReciprocal`, `Probability`,
`Probit` and `Logit`; `scale` holds `Linear` for them (the nearest scale an older
reader knows). `AxisSpecRecord::scale_offset` (`Option<f64>`,
`#[serde(default, skip_serializing_if = "Option::is_none")]`) holds the offset
of Offset Reciprocal and is written **only when it is not 273.15**, whatever the
scale, so an ordinary axis carries no new key and an offset typed then left by
switching scale is not lost. A missing or non-finite value reads as 273.15.
No `FORMAT_VERSION` change. The witness `tests/witnesses/v1/project.stf` was
regenerated with an Offset Reciprocal axis, a Probability axis and a non-default
offset; the file as it was with Ln and Log2 only is frozen in
`tests/witnesses/v1-before-more-axis-scales/`. Battery `b19` covers the known
kinds, a kind that disagrees with `scale`, and a NaN or infinite offset.

### Tick label factor (#676)

`AxisSpecRecord::tick_label_factor` (`Option<f64>`, skipped when `None`) is written
**only when it is not 1**, whatever the scale (a factor left by switching scale
comes back); absent, not finite or not above 0 reads as 1.
It is additive: no `FORMAT_VERSION` change, and an older version that saves the
file again loses it (announced in `CHANGELOG.md`). A theme never carries it. The `.stf` keeps the data
values of the range and the reference lines; only Graph Properties shows them
times the factor. The witness `tests/witnesses/v1/project.stf` was regenerated
(factor 100 on the bottom axis); the file as it was is frozen in
`tests/witnesses/v1-before-tick-label-factor/`. Battery `b19` covers the absent,
read and damaged cases, `b13` a hostile factor.

### Tick label digits and notation (#689)

`AxisSpecRecord::tick_label_digits` (`Option<u8>`, skipped when `None`) is the
number of significant digits of the tick labels written in Scientific and
Engineering notation. It is written **only when it is not the default 2** (the
constant `DEFAULT_TICK_LABEL_DIGITS`, frozen for good, rule #634: a file without
the key re-saves byte for byte), whatever the scale; absent or outside 1 to 10
reads as 2.

`AxisSpecRecord::tick_label_notation` (`Option<TickNotationRecord>`, skipped when
`None`) is how the labels are written: `Decimal`, `Scientific` or `Engineering`.
It is written **only when it is not Automatic** (the writing every file had); a
name from a later version reads as Automatic (`#[serde(other)]`, invariant 10).

Both are additive: no `FORMAT_VERSION` change; an older version that saves the
file again loses them (announced in `CHANGELOG.md`). The Axes theme family
carries both (like "Label every"). The witness `tests/witnesses/v1/project.stf`
was regenerated (4 digits on the left axis, Scientific on the top one); the file
as it was is frozen in `tests/witnesses/v1-before-tick-label-digits/`. Battery
`b19` covers the absent, read, damaged and unknown cases, `b13` a hostile value.

### Derived top axis unit (#657)

`AxisSpecRecord::derived` (`Option<AxisDerivationRecord>`, skipped when `None`) is
the unit the top axis of an ordinary layer shows, derived from the bottom axis
(`NmToWavenumber`, `NmToEv`, `WavenumberToNm`, `WavenumberToEv`, `EvToNm`). It is
additive: no `FORMAT_VERSION` change, and an older version that saves the file
again loses it (announced in `CHANGELOG.md`). A name this version does not know
reads as `Other`, which is a plain mirror (invariant 10). The graph payload of
an embedded object carries it with the rest of the `.stf` body (no
`PAYLOAD_VERSION` change). The unit belongs to the theme's Axes part. The
witness `tests/witnesses/v1/project.stf` was regenerated (a unit on Fig1's top
axis); the file as it was is frozen in `tests/witnesses/v1-before-derived-unit/`.
Battery `b19` covers the absent, read and unknown cases.

### Reference lines (#665)

`AxisSpecRecord::reference_lines` (`Vec<ReferenceLineRecord>`, a record struct)
carries the reference lines of an axis:
`#[serde(default, skip_serializing_if = "Vec::is_empty")]`, so an axis without
any writes no new key and its bytes do not move, and a file without the key
reads as empty lists. A non-finite value is not written. The same record serves
the graph payload of a document (#576) and the themes; a theme never carries
or applies a reference line (capture clears them, `apply` does not copy them).
No `FORMAT_VERSION` or `PAYLOAD_VERSION` change. An older version ignores the
key and drops the lines when it saves the file again (announced in
`CHANGELOG.md`). The witness `tests/witnesses/v1/project.stf` was regenerated
with one line on one axis; the file as it was is frozen in
`tests/witnesses/v1-before-reference-lines/`: it reads back with empty lists,
and the current project without its line writes exactly its bytes. Battery
`b19` covers the key absent, present, and a NaN value.

Colour and dash (#686): each record also has `color: String` and `style`
(`ReferenceLineStyleRecord`: `Solid`, `Dash`, `Dot`), both
`#[serde(default, skip_serializing_if = …)]`, so an automatic solid line writes
neither key and keeps its bytes. An unknown dash name reads as Solid
(`serde(other)`; `LineStyleRecord` has no fallback); an unreadable colour is
kept and drawn as Auto. No `FORMAT_VERSION` change; an older version drops both
when it saves again. The current witness has a red dashed line; the file as it
was is frozen in `tests/witnesses/v1-before-reference-line-styles/`.
