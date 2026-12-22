#!/usr/bin/env bash
# Build a checkout and open it on the user's screen (#413, #417).
#
#   scripts/try.sh [--dir <folder>] [--dry-run] [--release] [--python] [--ask-save] [<file.stf>]
#
# <folder> is the checkout to build and open (a worktree, the main checkout…); without --dir, the checkout
# holding this script. It prints the folder, its branch and the commits not yet on the target branch
# ($AIDEVDESK_TARGET, else `main`), builds `stokesforge-app` with the folder's own target
# (CARGO_TARGET_DIR=<folder>/target) and runs it in native Wayland (WAYLAND_DISPLAY kept, STOKESFORGE_X11 unset)
# on the user's own preferences (no separate config folder) with the demo project open (STOKESFORGE_DEMO=1, as
# the run-stokesforge driver does). Exit status: the build's, else the app's.
# AIDevDesk trial entries launch it through `aidevdesk stokesforge try <item>` (`.aidevdesk.toml`), which finds the
# item's worktree, or makes a temporary one for a paused item, and calls `scripts/try.sh --dir <worktree>`.
# <file.stf> (#518) opens that project instead of the demo: a fresh copy in a scratch folder at every run
# (the original is never written); a missing file or another extension is refused.
# --dry-run prints the build and run commands without running them (and creates nothing).
# --release (#474) builds with `cargo build --release` and runs the release binary of the same folder (debug
# stays the default, for its build time; debug is much slower to draw).
# --python (#549, #616) is accepted and does nothing since #639: scripts and extensions run in a separate
# uv-managed Python on every build, so there is no feature to switch on.
# --ask-save (#682) brings back the "unsaved project" question on close; a trial otherwise closes without it
# (STOKESFORGE_SAVE_PROMPT=0, whether it opened the demo or a .stf file; New and Open still ask).
# The build is a plain `cargo build`: through AIDevDesk's cargo shim, a build the user types in a terminal starts
# at once, outside the agents' queue, so a trial never waits behind agent builds.
set -euo pipefail

dry=0
release=0
python=0
ask_save=0
wt=""
file=""
while [ "$#" -gt 0 ]; do
    case "$1" in
    --dry-run) dry=1 ;;
    --release) release=1 ;;
    --python) python=1 ;;
    --ask-save) ask_save=1 ;;
    --dir)
        [ "$#" -ge 2 ] || { echo "try.sh: --dir needs a folder" >&2; exit 2; }
        wt="$2"
        shift
        ;;
    --dir=*) wt="${1#--dir=}" ;;
    -h | --help) sed -n '2,24p' "$0"; exit 0 ;;
    -*) echo "try.sh: unknown option $1" >&2; exit 2 ;;
    *) if [ -z "$file" ]; then file="$1"; else echo "try.sh: too many arguments" >&2; exit 2; fi ;;
    esac
    shift
done

[ -n "$wt" ] || wt="$(dirname "$0")/.."
[ -d "$wt" ] || { echo "try.sh: no such folder: $wt" >&2; exit 1; }
wt="$(cd "$wt" && pwd)"
[ -f "$wt/Cargo.toml" ] || { echo "try.sh: $wt is not a StokesForge checkout (no Cargo.toml)" >&2; exit 1; }

branch="$(git -C "$wt" symbolic-ref --short -q HEAD 2> /dev/null || echo "(detached)")"
target="${AIDEVDESK_TARGET:-main}"
echo "== $wt: $branch at $(git -C "$wt" log -1 --format='%h %s' 2> /dev/null || echo '(no commit)')"
if [ "$branch" != "$target" ] && git -C "$wt" rev-parse --verify -q "$target" > /dev/null; then
    echo "== commits not yet on $target"
    git --no-pager -C "$wt" log --format='%h %s' "$target..HEAD"
fi

if [ -n "$file" ]; then
    [ -f "$file" ] || { echo "try.sh: no such file: $file" >&2; exit 1; }
    case "$file" in *.stf) ;; *) echo "try.sh: not a .stf file: $file" >&2; exit 1 ;; esac
fi
export CARGO_TARGET_DIR="$wt/target"
if [ "$python" = 1 ]; then
    echo "try.sh: --python has no effect since #639 (scripts run out of process on every build)" >&2
fi
if [ "$release" = 1 ]; then
    build=(cargo build --release -p stokesforge-app --manifest-path "$wt/Cargo.toml")
    run=("$wt/target/release/stokesforge-app")
else
    build=(cargo build -p stokesforge-app --manifest-path "$wt/Cargo.toml")
    run=("$wt/target/debug/stokesforge-app")
fi
if [ -n "$file" ]; then
    if [ "$dry" = 1 ]; then
        copy="${TMPDIR:-/tmp}/stokesforge-try.XXXXXX/$(basename "$file")"
    else
        copy="$(mktemp -d "${TMPDIR:-/tmp}/stokesforge-try.XXXXXX")/$(basename "$file")"
        cp -- "$file" "$copy"
    fi
    run+=("$copy")
fi
# The extensions run in a uv-managed Python (#638): the build finds the uv of this checkout's
# vendor/uv/ (ignored by git, so a fresh worktree has none yet), never one on PATH.
need_uv=0
if [ -f "$wt/vendor/uv/lock.env" ] && [ ! -x "$wt/vendor/uv/uv" ] && [ -x "$wt/scripts/uv-vendor.sh" ]; then need_uv=1; fi
# The base set (Python + numpy and scipy wheels, #641) the default environment builds from offline.
need_dist=0
if [ -f "$wt/vendor/uv/lock.env" ] && [ ! -f "$wt/vendor/uv/python-dist/python-version" ] && [ -x "$wt/scripts/python-dist-vendor.sh" ]; then need_dist=1; fi
if [ "$dry" = 1 ]; then
    [ "$need_uv" = 0 ] || echo "would vendor uv: $wt/scripts/uv-vendor.sh"
    [ "$need_dist" = 0 ] || echo "would vendor the base set: $wt/scripts/python-dist-vendor.sh"
    echo "CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
    echo "STOKESFORGE_SAVE_PROMPT=$ask_save"
    printf 'would build:'; printf ' %q' "${build[@]}"; printf '\n'
    printf 'would run:'; printf ' %q' "${run[@]}"; printf '\n'
    exit 0
fi
if [ "$need_uv" = 1 ]; then
    "$wt/scripts/uv-vendor.sh" || echo "try: uv could not be vendored (network?): extensions will not start, their log says why" >&2
fi
if [ "$need_dist" = 1 ]; then
    "$wt/scripts/python-dist-vendor.sh" || echo "try: the base set could not be fetched (network?): the first Python use will need the network" >&2
fi
"${build[@]}"
unset STOKESFORGE_X11
export STOKESFORGE_DEMO=1
export STOKESFORGE_SAVE_PROMPT="$ask_save"
exec "${run[@]}"
