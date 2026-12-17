#!/usr/bin/env bash
# Runs the Python tests: bridge, scripts, robustness, application and CLI
# against the same vendored interpreter.
#
# Three things to set (by scripts/python-env.sh, shared with extension-bench.sh),
# and nothing more:
#   - PYO3_CONFIG_FILE: where PyO3 finds libpython at COMPILE time (pitfall no. 1);
#   - RUSTFLAGS -rpath: where the test binary finds libpython at RUN time
#     (pitfall no. 2). Here the rpath is absolute: the test binary is not
#     distributed; the distribution is what uses $ORIGIN;
#   - STOKESFORGE_PYTHON_HOME: the embedded prefix, for tests only.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/python-env.sh
source "$REPO_ROOT/scripts/python-env.sh"

cd "$REPO_ROOT"
# The uv tests of the extensions (#638) need the vendored uv (scripts/uv-vendor.sh)
# and the network; without the binary they print that they are skipped.
if [[ -z "${STOKESFORGE_UV:-}" && -x "$REPO_ROOT/vendor/uv/uv" ]]; then
    export STOKESFORGE_UV="$REPO_ROOT/vendor/uv/uv"
fi
# One invocation per crate rather than a single `-p A -p B`: each has its own
# `python` feature, and `set -e` stops everything as soon as one fails.
cargo test -p stokesforge-python --features python "$@"
cargo test -p stokesforge-script --features python "$@"

# The extension host (#616): no `python` feature in that crate (it never links
# Python); the Python side is exercised through stokesforge-app below.
cargo test -p stokesforge-extensions "$@"

# Robustness bench, boundary batteries (b7, b9).
#
# `RUST_TEST_THREADS=1` rather than `-- --test-threads=1`: the latter would
# take the only `--` that cargo accepts, and so would prevent writing
# `scripts/python-test.sh -- --ignored`. The variable does exactly the same,
# without competing for the position of the arguments.
#
# Why a single thread: these batteries share one interpreter and one script
# engine per test file (CPython starts only once per process), and the
# interruption cases read `is_running()`, which only makes sense if a single
# script runs at a time.
#
# The REPRODUCTIONS of anomalies are `#[ignore]` there (see the crate's top
# doc): this line runs only the guards, and stays green. To replay the
# reproductions of the Python boundary:
#     scripts/python-test.sh -- --ignored
RUST_TEST_THREADS=1 cargo test -p stokesforge-robustness --features python "$@"

# Console integration and headless CLI: same variables, same runtime.
# The state (script console, lazy bridge) lives in `stokesforge-app-state`
# since #263; the `stokesforge-app` shell relays the feature.
cargo test -p stokesforge-app-state --features python "$@"
cargo test -p stokesforge-app --features python "$@"
cargo test -p stokesforge-cli --features python "$@"
