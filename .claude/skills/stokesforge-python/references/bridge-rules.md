# Bridge rules: the channel, arrays, Stop

Read from `stokesforge-python` before touching the host/runner channel or `python/pyst/`.

## Invariant 9 — no Python in the application process

Source: `docs/invariants.md` § 9. No Python in the application process; `docs/python-and-scripting.md` § No Python in the application process — the part the build holds.

1. The application and its crates link no CPython and no binding (`pyo3`, `numpy` crate): `crates/stokesforge-arch-guard/tests/no_python_binding.rs` refuses them in the workspace resolution.
2. The actor never talks to Python: a script's operation reaches it as an ordinary request made by the host side of `stokesforge-script` (`host/dispatch.rs` decodes the JSON of a `call`, `bridge.rs` and the other operation files hold the Rust logic and name no Python type).
3. The Python is a process started by `stokesforge-extensions::launch` (the one place a process starts) on a uv-managed interpreter: never PATH, never `uv run`.

If the runner dies in the middle of a run, the host aborts the run's `Script` group (one sentence to the user, a fresh runner at the next run, console variables lost).

## Arrays: copies in both directions

Source: `docs/python-and-scripting.md` § Arrays: copies in both directions.

| Direction | Mechanism |
|---|---|
| host → script (`column`) | one `f64` block, read in the runner as a read-only numpy array: a **bit-identical copy** (NaN, `-0.0`), 10M points = 80 MB per read |
| host → script (`values`) | JSON cells `float` / `str` / `None` |
| script → host (write) | the array's bytes in the block, copied into a new `Vec<f64>` |

NaN never travels through JSON (it would become `null`): the block carries bits, the header carries the kinds. `None`, `""`, NaN and `-0.0` stay distinct in `set_values`; `True` and integers beyond 2^53 are refused. A block larger than a frame is chunked (`wire::chunk_f64`; `STOKESFORGE_SCRIPT_CHUNK_F64` lowers it for tests). `values` never re-parses texts; `column` refuses mixed columns.

## Stop (generation-guarded, no kill)

Half 1: the host answers the next `pyst` call with `interrupted`. Half 2: the runner's reader thread calls `PyThreadState_SetAsyncExc` on the main thread, held while a frame is being written and guarded by the run's generation, so a Stop after a run never hits the next one. The process is not killed (console variables survive); a bare `except:` loop that never touches `pyst` resists, as before; a native call runs to the end.

## Runner isolation and the test interpreter

The runner starts as `<python> -I -B -X utf8 …/pyst/_runner.py`, with every `PYTHON*` and `UV_*` variable removed; its channel is moved to private descriptors before any import (fd 0 → null, fd 1 → fd 2). It has its own copy of the protocol module in `runtime/`, so an extension cannot `import pyst`. The default environment (numpy + scipy) is shared with block-less extensions; override with `STOKESFORGE_SCRIPT_PYTHON` (absolute path, tests and development). A PEP 723 block in a script file is ignored. Changing the pinned packages: `environment.rs` and the test lock under `vendor/uv/`; the interface and menus never depend on scipy.
