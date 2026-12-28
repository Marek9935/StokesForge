#!/usr/bin/env bash
# Whole-workspace test run (#452): cargo-nextest when installed (tests in
# parallel processes, no-fail-fast), then the doc tests that nextest does not
# run; otherwise plain `cargo test --workspace`. Takes no argument: to filter,
# use `cargo test -p <crate> <name>`. It is the project's `test` command for AIDevDesk
# (`.aidevdesk.toml`): `aidevdesk test <item>` runs it and, when it passes on a clean tree,
# stamps the tested commit (`<git common dir>/aidevdesk/tested/<sha>`); this script writes no stamp.
#
# It first runs `cargo fmt --all -- --check` and scripts/french-guard.py (the CI job `fmt`), then checks
# that the license supplements still match Cargo.lock (the CI job `licenses`, #589). On a full run on a
# Linux host it then runs scripts/windows-check.sh (#659): clippy for the Windows target, so code that only
# builds or lints cleanly on Unix fails here rather than in the CI job `test-windows` after the merge,
# then scripts/script-tests.sh, the script tests of the CI job `fmt` (#692, about 20 s).
#
# SHORT RUN (#619). When every file changed since a commit AIDevDesk stamped as tested (any ancestor
# of HEAD) is documentation, only the checks that read documentation run: fmt, French guard, license
# supplements, stokesforge-arch-guard, the guards of stokesforge-app (docs/gestures.md, docs/windows.md),
# the frozen pyst API test and, when manual/ changed, the manual tests. A stamped short run may serve as
# the next baseline: a file changed between the full baseline and a later commit changed in one of the
# steps between them, so a chain of documentation-only steps is still documentation only. Documentation =
# root *.md, docs/**/*.md, .claude/**/*.md, .codex/**/*.md, manual/src/**/*.md. Scripts, CI files, code,
# images and everything else need the full run. `SF_FULL=1` forces the full run. Without AIDevDesk there
# is no stamp, hence always the full run.
#
# TRIM (#648). After a green FULL run that started on a clean tree and left HEAD where it was, when
# AIDevDesk is installed, it lists the tests with a no-op `cargo nextest run --workspace --no-run
# --cargo-message-format json` (class small) and runs `aidevdesk cargo-template trim <this checkout> <log>
# --incremental`, which deletes the test binaries that listing no longer names and empties
# debug/incremental (1 to 6 GB; the next rebuild of the app takes about 20 s more, once). SF_NO_TRIM=1
# skips. A failure prints one line and never changes the exit code.
#
#   scripts/test-all.sh
set -euo pipefail
if [ "$#" -ne 0 ]; then
    echo "test-all.sh takes no argument; filter with: cargo test -p <crate> <name>" >&2
    exit 2
fi
cd "$(dirname "$0")/.."
# Git Bash on Windows: `python3` falls back to `python` (#627).
# shellcheck source=python3-fallback.sh
. scripts/python3-fallback.sh
start_head="$(git rev-parse HEAD 2> /dev/null || true)"
start_dirty="$(git status --porcelain 2> /dev/null || echo unknown)"
# The fast checks of the CI job `fmt` first, so the stamp also means they pass (#523: #521
# reached main with a French-guard failure because nothing local ran it before delivery).
cargo fmt --all -- --check
if [ -f scripts/french-guard.py ]; then python3 scripts/french-guard.py; fi
# #589: a changed Cargo.lock needs the supplements reviewed, or the CI job `licenses` goes red.
notices=vendor/crate-license-notices
if [ -f "$notices/checksums.sha256" ] && ! sha256sum --check --quiet "$notices/checksums.sha256"; then
    # #735: say how to refresh the fingerprints; a new workspace crate needs nothing more.
    {
        echo "test-all: license supplements are stale: Cargo.lock, NOTICE.txt or provenance.json changed since $notices/checksums.sha256."
        echo "  Only workspace crates changed (a crate added, a version bumped): refresh the fingerprints with"
        echo "    sha256sum Cargo.lock $notices/NOTICE.txt $notices/provenance.json > $notices/checksums.sha256"
        echo "  A third-party crate added or updated: review the supplements first, see $notices/README.md (Updating)."
    } >&2
    exit 1
fi

# #639: tests that run the out-of-process Python (script engine, extension host, robustness
# b7/b9, application state, CLI) need an interpreter: the test one of scripts/python-env.sh
# (vendored uv, exact numpy/scipy pins, cached under ~/.cache/stokesforge/test-python). It also
# sets STOKESFORGE_REQUIRE_PYTHON=1, so such a test cannot skip silently.
# shellcheck source=python-env.sh
. scripts/python-env.sh

# Documentation-only change against a fully tested ancestor (#619)? Same list as `[merge] no_retest`
# of .aidevdesk.toml (#750): keep both in sync.
is_doc_path() {
    case "$1" in
        docs/*.md | .claude/*.md | .claude/*/*.md | .claude/*/*/*.md | .claude/*/*/*/*.md | .claude/skills/*/.aidevdesk-stamp | .codex/*.md | manual/src/*.md | manual/src/*/*.md | manual/src/*/*/*.md) return 0 ;;
        */*) return 1 ;;
        *.md) return 0 ;;
        *) return 1 ;;
    esac
}
short=0
stamps_dir="$(git rev-parse --path-format=absolute --git-common-dir 2> /dev/null || true)/aidevdesk/tested"
if [ -z "${SF_FULL:-}" ] && [ -n "$start_head" ] && [ -d "$stamps_dir" ]; then
    # Newest stamps first (AIDevDesk names a stamp by the commit's 40-hex sha).
    for st in $(cd "$stamps_dir" && ls -t | grep -E '^[0-9a-f]{40}$' | head -60); do
        [ "$st" != "$start_head" ] || continue   # the head itself: rerun in full, never a no-op
        git merge-base --is-ancestor "$st" "$start_head" 2> /dev/null || continue
        changed="$(git diff --name-only "$st" "$start_head" 2> /dev/null)" || continue
        ok=1
        while IFS= read -r f; do
            [ -z "$f" ] || is_doc_path "$f" || { ok=0; break; }
        done <<< "$changed"
        [ "$ok" = 1 ] || continue
        short=1
        base="$st"
        break
    done
fi

# #659: the Windows check, on a full run from Linux (on Windows the tests themselves build natively).
if [ "$short" = 0 ] && [ "$(uname -s)" = Linux ]; then
    scripts/windows-check.sh
    # #692: the script tests of the CI job `fmt` (one list), so a change to a script cannot go red there
    # after a green local run. Not present in the sandbox of scripts/tools-test.sh: no recursion.
    if [ -f scripts/script-tests.sh ]; then scripts/script-tests.sh; fi
fi

if [ "$short" = 1 ]; then
    echo "test-all: only documentation changed since the tested commit $base: short run (#619)"
    manual_changed="$(git diff --name-only "$base" "$start_head" -- manual | head -1)"
    cargo test -p stokesforge-arch-guard
    cargo test -p stokesforge-app --test guards
    cargo test -p stokesforge-script --test frozen_api
    if [ -n "$manual_changed" ]; then
        cargo test -p stokesforge-app --test manual_labels
        cargo test -p stokesforge-app --lib manual
    fi
elif cargo nextest --version > /dev/null 2>&1; then
    cargo nextest run --workspace --no-fail-fast
    cargo test --workspace --doc
else
    cargo test --workspace
fi

# #648: after a green FULL run on a clean tree, free the stale test binaries of this checkout's target
# (AIDevDesk's cargo-template module). Never on a short or red run, never fatal: a failure prints one
# line, the exit code stays that of the tests.
if [ "$short" = 1 ] || [ -n "${SF_NO_TRIM:-}" ] || [ -z "$start_head" ] || [ -n "$start_dirty" ] \
    || [ "$(git rev-parse HEAD)" != "$start_head" ] || ! command -v aidevdesk > /dev/null 2>&1; then
    exit 0
fi
trim_log="$(mktemp "${TMPDIR:-/tmp}/sf-trim.XXXXXX")" || exit 0
if cargo nextest --version > /dev/null 2>&1; then
    list_cmd=(cargo nextest run --workspace --no-run --cargo-message-format json)
else
    list_cmd=(cargo test --workspace --no-run --message-format json)
fi
if AIDEVDESK_BUILDQ_CLASS=small "${list_cmd[@]}" > "$trim_log" 2> /dev/null; then
    aidevdesk cargo-template trim "$PWD" "$trim_log" --incremental || echo "test-all: trim failed (ignored)" >&2
else
    echo "test-all: trim skipped: the no-op test listing failed" >&2
fi
rm -f "$trim_log"
