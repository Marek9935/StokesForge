#!/usr/bin/env bash
# Runs the tests that need a Python interpreter (#639): the out-of-process script
# engine, the extension host, the robustness batteries b7/b9, the application
# state and the CLI. The interpreter is the test one of scripts/python-env.sh
# (vendored uv, exact numpy/scipy pins); STOKESFORGE_REQUIRE_PYTHON=1 means a
# test cannot silently skip for lack of it.
#
# Extra arguments go to every `cargo test` (e.g. `scripts/python-test.sh -- --ignored`).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/python-env.sh
source "$REPO_ROOT/scripts/python-env.sh"

cd "$REPO_ROOT"
cargo test -p stokesforge-script "$@"
cargo test -p stokesforge-extensions "$@"

# Robustness batteries (b7, b9). `RUST_TEST_THREADS=1` rather than
# `-- --test-threads=1`: the latter would take the only `--` cargo accepts, and
# prevent `scripts/python-test.sh -- --ignored` (the reproductions of anomalies
# are #[ignore]). One script at a time: the interruption cases read `is_running()`.
RUST_TEST_THREADS=1 cargo test -p stokesforge-robustness "$@"

cargo test -p stokesforge-app-state "$@"
cargo test -p stokesforge-app "$@"
cargo test -p stokesforge-cli "$@"
