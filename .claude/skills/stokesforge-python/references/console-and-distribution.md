# Script console and distribution

Read from `stokesforge-script` when touching the console or the packages.

## The console never freezes the window

Source: `docs/application/state-and-console.md` § The script console does not freeze the window. `ScriptEngine::run` **blocks** until the script ends, so three decisions live in `stokesforge-app-state/src/state.rs`, not in `app.rs`:

1. no Python process starts at window opening — the first `RunScript` prepares the interpreter (uv, `state/script_python.rs`) in its detached thread (locked by `stokesforge-app-state/tests/script_bridge_lazy.rs`);
2. `RunScript` never blocks: the work goes to a detached thread and the call returns;
3. `poll_script` is called every frame and applies the result when ready.

A tiny interruption thread keeps `ScriptEngine::interrupt` non-blocking. A Python exception is not an application error: its full trace shows, status not in error. `ScriptOutput` is a deliberate copy of `stokesforge_script::ScriptOutcome`: a field added to one is mirrored in the other.

The painted console lives in `stokesforge-app/src/app/script_console.rs` (`script_header`, `script_contents`, `script_panel`), tested without a window. Its texts are `script-*` keys via `tr!`. Detached console (#100): the same `script_contents` paints attached and detached from the shared `AppState` (the detached window locks the app in its own pass, `app/detached_panel.rs`, and edits `script_source` directly); engine and job stay in the `AppState`; polling continues when View hides the console.

## Script files (#552)

`ScriptEngine::run_file(path)` (`stokesforge-script/src/host/engine.rs`) is the file counterpart of `run`: the host reads the file and sends its bytes in `run`; the runner (`python/pyst/_files.py`) compiles them under the absolute name, fresh namespace that is `sys.modules["__main__"]`, folder first in `sys.path`, `sys.dont_write_bytecode`, then restoration and a purge of the modules under the folder (outside `sys.prefix` and its relatives, native extensions kept). The console's #312 read-version table is taken away for the run and put back. The runner is in UTF-8 mode on every system (`-X utf8`), so accented folders import and `open()` reads UTF-8 (test `a_folder_with_accents_is_importable`). The engine lives in a shared slot of `AppState` filled by the run thread, so Stop works in the very first run; a Stop before the script runs (Python still being prepared) is kept in `script_stop_pending` and applied by `poll_script`. Contract: `docs/python-and-scripting.md` § Running a script file.

## Running a file from the window (#552)

`Action::RunScriptFile { path }`, `RunScriptAgain` and `ConfirmScriptDrop(bool)` go through `AppState::start_script(ScriptJob::{Text,File})`, the single door of the console and of file runs (detached thread, `engine.run_file`; the file is never read in `dispatch`). `last_script_file` lives in the state only (never `.stf`, never preferences; it sets the picker's folder through `folder_candidates`, `PickRequest::RunScriptFile` does not feed the Import memory). The console is revealed through `take_script_reveal`, not by reading the frame's actions. A `.py`/`.pyst` drop is `DropPlan::scripts`, confirmed by `pending_script_drop` (`confirmations::script_drop_dialog`); witnesses in `tests/script_panel.rs`, `tests/shell.rs` and `app/confirmations.rs`.

## Packaging

The program links no Python (#639), but every package ships StokesForge's `uv` and the base set `python-dist/` (Python archive, numpy and scipy wheels, #641): the default environment is built offline from it, the network is the fallback for a block the base set does not meet. `scripts/app-dist-windows.sh` (Git Bash) assembles the staging, validates it (window opened, emptied environment), compiles the installer `scripts/stokesforge.iss` (Inno Setup 6), installs into a folder with a space and an accent and uninstalls. Differences from Linux: no rpath, the C runtime linked statically (no Visual C++ DLL shipped; the staging check refuses a dynamic import), `PATH` reduced to `System32`, `MSYS2_ARG_CONV_EXCL='*'` for `/DIR=…`. `stokesforge-app` is a windowed subsystem in release and reattaches to the parent terminal (`console_windows.rs`).

Linux: `scripts/app-dist.sh`, `scripts/cli-dist.sh`. Notices and policy: `docs/license-and-extensions.md` § Third-party licenses and distribution.
