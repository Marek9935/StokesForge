#!/usr/bin/env bash
# Whole-workspace test run (#452): cargo-nextest when installed (tests in
# parallel processes, no-fail-fast), then the doc tests that nextest does not
# run; otherwise plain `cargo test --workspace`. Takes no argument: to filter,
# use `cargo test -p <crate> <name>`.
#
# It first runs `cargo fmt --all -- --check` and scripts/french-guard.py (the CI job `fmt`), then checks
# that the license supplements still match Cargo.lock (the CI job `licenses`, #589).
# After a green run it writes the stamp `<git common dir>/sf-tested/<HEAD sha>` (#515), which
# scripts/deliver.sh requires before merging. The stamp is written only if the tree was
# clean (untracked files included) when the run started and HEAD did not move during it;
# otherwise a notice is printed and nothing is written. Stamps older than 30 days are pruned.
#
# TRIM (#648). Right after a FULL stamp (never a short, doc-only or red run) it lists the tests with a
# no-op `cargo nextest run --workspace --no-run --cargo-message-format json` (class small) and runs
# `scripts/template-target.sh trim <this worktree> <log>`, which deletes the test binaries that listing
# no longer names. SF_NO_TRIM=1 skips; SF_TRIM_INCREMENTAL=1 also drops debug/incremental (off by
# default, undecided), and it then removes the merged temporary worktrees of its package
# (`template-target.sh tmp-clean <n>`). A failure prints one line and never changes the exit code.
#
# SHORT RUN (#619). When every file changed since a commit that passed the FULL run (a stamp
# `<sha>`, any ancestor of HEAD) is documentation, only the checks that read documentation run:
# fmt, French guard, license supplements, stokesforge-arch-guard, the guards of stokesforge-app
# (docs/gestures.md, docs/windows.md), the frozen pyst API test and, when manual/ changed, the manual
# tests. It writes the stamp `<sha>.doc`, which deliver.sh accepts but which never serves as a
# baseline, so a chain of short runs cannot drift away from a full one. Documentation = root
# *.md, docs/**/*.md, .claude/**/*.md, .codex/**/*.md, manual/src/**/*.md. Scripts, CI files, code,
# images and everything else need the full run. `SF_FULL=1` forces the full run.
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
    echo "test-all: license supplements are stale, see $notices/README.md (Updating)" >&2
    exit 1
fi

# #639: tests that run the out-of-process Python (script engine, extension host, robustness
# b7/b9, application state, CLI) need an interpreter: the test one of scripts/python-env.sh
# (vendored uv, exact numpy/scipy pins, cached under ~/.cache/stokesforge/test-python). It also
# sets STOKESFORGE_REQUIRE_PYTHON=1, so such a test cannot skip silently.
# shellcheck source=python-env.sh
. scripts/python-env.sh

# Documentation-only change against a fully tested ancestor (#619)?
is_doc_path() {
    case "$1" in
        docs/*.md | .claude/*.md | .claude/*/*.md | .claude/*/*/*.md | .claude/*/*/*/*.md | .codex/*.md | manual/src/*.md | manual/src/*/*.md | manual/src/*/*/*.md) return 0 ;;
        */*) return 1 ;;
        *.md) return 0 ;;
        *) return 1 ;;
    esac
}
short=0
stamps_dir="$(git rev-parse --path-format=absolute --git-common-dir 2> /dev/null || true)/sf-tested"
if [ -z "${SF_FULL:-}" ] && [ -n "$start_head" ] && [ -d "$stamps_dir" ]; then
    # Newest full stamps first (a stamp is a file named by the 40-hex sha, no suffix).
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

if [ "$short" = 1 ]; then
    echo "test-all: only documentation changed since the fully tested commit $base: short run (#619)"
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

# Green: stamp the tested commit (#515).
if [ -z "$start_head" ]; then
    exit 0
elif [ -n "$start_dirty" ]; then
    echo "test-all: tests passed, but the tree was not clean when they started: no stamp written" >&2
elif [ "$(git rev-parse HEAD)" != "$start_head" ]; then
    echo "test-all: tests passed, but HEAD moved during the run: no stamp written" >&2
else
    stamps="$(git rev-parse --path-format=absolute --git-common-dir)/sf-tested"
    mkdir -p "$stamps"
    if [ "$short" = 1 ]; then
        : > "$stamps/$start_head.doc"
        echo "test-all: short-run stamp written for $start_head"
    else
        : > "$stamps/$start_head"
        echo "test-all: stamp written for $start_head"
    fi
    find "$stamps" -type f -mtime +30 -delete
    # #648: after a FULL green run, free the stale test binaries of this worktree's target. Never on a
    # short or red run, never fatal (a failure prints one line, the exit code stays that of the tests).
    if [ "$short" != 1 ] && [ -z "${SF_NO_TRIM:-}" ]; then
        trim_log="$(mktemp "${TMPDIR:-/tmp}/sf-trim.XXXXXX")" || trim_log=""
        if [ -n "$trim_log" ]; then
            if cargo nextest --version > /dev/null 2>&1; then
                list_cmd=(cargo nextest run --workspace --no-run --cargo-message-format json)
            else
                list_cmd=(cargo test --workspace --no-run --message-format json)
            fi
            trim_args=()
            [ "${SF_TRIM_INCREMENTAL:-}" != 1 ] || trim_args=(--incremental)
            if SF_CARGO_QUEUE_CLASS=small "${list_cmd[@]}" > "$trim_log" 2> /dev/null; then
                scripts/template-target.sh trim "$PWD" "$trim_log" "${trim_args[@]}" || echo "test-all: trim failed (ignored)" >&2
            else
                echo "test-all: trim skipped: the no-op test listing failed" >&2
            fi
            rm -f "$trim_log"
        fi
    fi
    # Its temporary worktrees (tmp/<n>-*) already merged into this package's branch go too.
    pkg="$(git symbolic-ref --short -q HEAD 2> /dev/null | sed -n 's#^feature/\([0-9][0-9]*\)-.*#\1#p')"
    if [ -n "$pkg" ] && [ -z "${SF_NO_TRIM:-}" ]; then
        scripts/template-target.sh tmp-clean "$pkg" || echo "test-all: tmp-clean failed (ignored)" >&2
    fi
fi
