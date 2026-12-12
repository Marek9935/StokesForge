#!/usr/bin/env bash
# T12 of #616: the round trip of an extension tool through the real child
# process (stokesforge-app --extension-host), in release mode: p50/p95/p99 of
# 1000 runs on 64 k points, and the cost of the first send. Fails if p95 > 10 ms.
#
#     scripts/extension-bench.sh
#
# The machine matters: close the other builds first, and say how loaded it was
# when quoting a number.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/python-env.sh
source "$REPO_ROOT/scripts/python-env.sh"

cd "$REPO_ROOT"
cargo test --release -p stokesforge-app --features python --test extension_roundtrip \
    "$@" -- --ignored --nocapture
