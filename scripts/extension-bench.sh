#!/usr/bin/env bash
# T12 of #616: the round trip of an extension tool through the real child
# process (stokesforge-app --extension-host), in release mode: p50/p95/p99 of
# 1000 runs on 64 k points, and the cost of the first send. Fails if p95 > 10 ms.
#
#     scripts/extension-bench.sh            # the round trip (T12 of #616)
#     scripts/extension-bench.sh --drag     # the preview latency in the real
#                                           # application (#617, lot D): from the
#                                           # slider's input event to the frame that
#                                           # shows it, 64 k points, p95 <= 33 ms,
#                                           # under a headless mutter
#
# The machine matters: close the other builds first, and say how loaded it was
# when quoting a number.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/python-env.sh
source "$REPO_ROOT/scripts/python-env.sh"

cd "$REPO_ROOT"
if [ "${1:-}" = "--drag" ]; then
    shift
    exec cargo test --release -p stokesforge-app --features python --test extension_bench \
        "$@" -- --ignored --nocapture --test-threads=1
fi
cargo test --release -p stokesforge-app --features python --test extension_roundtrip \
    "$@" -- --ignored --nocapture
