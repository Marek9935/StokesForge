# Script writes, plotting and messages

Read from `stokesforge-script` before adding or changing what a script writes or sees. Contracts live in the tests named below and in `docs/python-and-scripting.md`.

## Writes go through the same undoable commands

- `Ctrl+Z` undoes what a script just wrote: that is the end criterion of the core (`stokesforge-script/tests/mutations.rs`, `script_panel`). The `Script` macro, `set_values` against `set_column` and `undo()`: `.claude/rules/pyst.md` § `pyst` scripts. `set_values` also refuses `True` / `False`. Source: `docs/python-and-scripting.md` § Writes and undo of a script (#67).
- **Read version (#312)**: a new write exposed to scripts carries `expected_version` (kept at read by `ScriptContext`, optional keyword `expected_version=`, immediate `ConcurrentWriteError`, no retry). Source: `docs/python-and-scripting.md` § Read version (#312).
- **Formulas (#321)**: `meta["formula"]` reads and writes **column letters**; the only passage is `Tree::formula_from_letters`; writing another field keeps the **stored** formula, never a round trip through letters. A script never sees an id.
- `pyst.import_file` reuses `stokesforge-importer`, then the commands in an « Importer » macro.

## Plotting without a window

`pyst.plot` creates a `PlotSpec` by `AddGraph` or adds a series to the first layer (index 0 of `PlotSpec::panels`), with the interface's composition rules (`stokesforge_core::compose`, #257), never its own pairing or colours. A new group gesture is written in `PanelSpec` first (`crates/stokesforge-script/src/groups.rs`). `set_graph` sizes, total size, placement and text defaults: `.claude/rules/pyst.md` § `pyst` scripts ; the keys themselves: `docs/python-and-scripting.md` § `set_graph` and workbook editing (#331, batch 2). Explicit titles are Typst markup; automatic labels stay literal. Contract and SVG witnesses: `stokesforge-script/tests/graphs.rs`; source: `docs/python-and-scripting.md` § Native graphs (#68).

`stokesforge-cli run` uses the same engine and session, never a parallel Python API; it saves `--out` only on success (`docs/python-and-scripting.md` § CLI without a window (#71)).

## Texts a script sees are raw English

Exception messages of `pyst` (`UnknownPathError`, `BrokenReferenceError`, `InvalidValueError`, `ConcurrentWriteError`), numpy, interpreter and runner errors are **raw English**, never translated (#47). The console phrases `ScriptError` through `errors::script::error_message`; the traceback stays Python's. Output column names written by `pyst.analysis` come from `stokesforge_core::OutputName::english()` (#256): `pyst` never builds an output name itself. Docstrings (since #376) and parameter names are English.

## Tests

`stokesforge-script/tests/graphs.rs`, `mutations.rs`, `navigation.rs`, `analysis.rs`, `frozen_api.rs`; `stokesforge-cli/tests/run.rs`; `stokesforge-app-state/tests/script_panel.rs` and `script_bridge_lazy.rs`; robustness `b7` (Rust ↔ Python boundary) and `b9` (script under stress).
