#!/usr/bin/env bash
# Windows check from Linux (#659): clippy of the whole workspace for the Windows target, warnings as
# errors, so code that only compiles or lints cleanly on Unix is caught before the merge instead of in
# the CI job `test-windows` after it (#613, #659; docs/tests.md, "Reproducing a Windows compile error at
# home"). No VM and nothing runs: rustc type-checks for x86_64-pc-windows-gnu and nothing is linked. The
# C compiler and archiver of the build scripts (cc crate) are stubs that write empty files.
#
# Needs the Rust standard library for that target, once per machine:
#     rustup target add x86_64-pc-windows-gnu
# Without it the check fails with that command. About 1 min 45 the first time in a worktree, then a few
# seconds; about 1.5 GB in target/x86_64-pc-windows-gnu (measured 2026-12-21). It does not see the
# `cfg(windows)` branch of a build script (stokesforge-app/build.rs), which runs for the host: only the
# real runner does. scripts/test-all.sh runs it on a full run on Linux.
#
#   scripts/windows-check.sh
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
if ! rustc --print sysroot > /dev/null 2>&1 \
    || [ ! -d "$(rustc --print sysroot)/lib/rustlib/$target" ]; then
    echo "windows-check: the Rust target $target is missing; install it once with:" >&2
    echo "    rustup target add $target" >&2
    exit 1
fi
stub="target/windows-check-stub"
mkdir -p "$stub"
# The stubs are literal shell text: nothing in them must expand here.
# shellcheck disable=SC2016
printf '%s\n' '#!/bin/sh' 'prev=' 'for a; do [ "$prev" = -o ] && : > "$a"; prev=$a; done; exit 0' > "$stub/cc"
# shellcheck disable=SC2016
printf '%s\n' '#!/bin/sh' 'for a; do case "$a" in *.a) : > "$a";; esac; done; exit 0' > "$stub/ar"
chmod +x "$stub/cc" "$stub/ar"
CC_x86_64_pc_windows_gnu="$PWD/$stub/cc" CXX_x86_64_pc_windows_gnu="$PWD/$stub/cc" \
    AR_x86_64_pc_windows_gnu="$PWD/$stub/ar" \
    cargo clippy --workspace --all-targets --target "$target" -- -D warnings
