#!/usr/bin/env bash
# Template target (#523): a build of `main` that every new worktree starts from, kept current
# after each merge, never rebuilt cold for nothing.
#
#   scripts/template-target.sh refresh        warm incremental build of origin/main, then sweep
#   scripts/template-target.sh copy <worktree> copy the template target into a NEW worktree
#   scripts/template-target.sh clear-stale <wt> remove the leftover of an interrupted copy (chantier.sh rerun)
#   scripts/template-target.sh prune           empty the incremental/release of paused worktrees
#   scripts/template-target.sh trim <worktree> <json-log> [--incremental]   delete the stale test binaries (#648)
#   scripts/template-target.sh tmp-clean [<n>] remove merged temporary worktrees tmp/<n>-* (#648)
#   scripts/template-target.sh weekly          prune, tmp-clean, then a refresh if the template is oversize
#   scripts/template-target.sh status
#
# Layout (../_stokesforge/.template, SF_TEMPLATE_DIR): src/ is `git archive origin/main`, NOT a git
# worktree (a worktree would show in the colour lists); target/ its target dir; stamp = commit +
# `rustc -vV`; log/ the JSON of the last refresh; lock = flock file (refresh exclusive, copy shared);
# state = `warm`/`cold` + commit, present only while a refresh runs; pending = a refresh asked while one ran.
#
# refresh. src/ is synced by content (rsync --checksum --delete), so unchanged sources keep their mtime
# and cargo rebuilds only what the merge changed. The four commands are the build steps the agents
# run (same feature sets), all through the cargo queue shim. A WARM refresh (same toolchain, existing
# target: minutes) runs in the normal class `big` (the mode's jobs), so it starts at once even in
# background mode. A COLD one (no target, toolchain changed, or oversize after a sweep) runs in
# class `low` (2 jobs, last, never in background mode): the old template is useless then. Their JSON messages list every artifact built or found fresh; scripts/template-sweep.py
# then deletes the rest of target/ (stale deps, fingerprints, build dirs) and `incremental/`.
# `cargo clean` + a cold rebuild happen only when the toolchain changed (stamp) or the target is
# still above SF_TEMPLATE_MAX_KB (default 80 GB) after a sweep. A refresh asked while one runs
# writes `pending` and exits 0; the running one does one more pass. Refuses without the installed shim.
#
# copy. Only for a worktree that has no target/ (chantier.sh calls it right after creating one).
# `cp -a` (a reflink on XFS) of debug and release, NEVER hard links (cargo rewrites fingerprints and outputs in place).
# While a WARM refresh holds the lock, copy waits for it (flock -w on the lock, SF_TEMPLATE_WAIT_S,
# default 900 s; never a loop; it never calls cargo, so it holds nothing of the queue) and then
# copies the fresh template; after the timeout it skips (cold first build). During a COLD rebuild
# it does not wait: skipped at once. Skipped, with one line saying why, also when there is no
# template, or less than SF_DISK_FLOOR_KB (40 GB, workflow-lib.sh) is free (SF_DF_AVAIL_KB fixes it in tests). #648: the
# copy is a reflink on the dev volume (XFS), free at copy time: it is made whenever the floor allows, however
# big the template; the first build of the worktree then rewrites the workspace crates (~50 GB of real disk).
#
# interrupted copy (#528). The copy goes to <wt>/.target-copying (ignored by git), holding flock -x on that
# folder, and is renamed to target/ at the end; INT/TERM/HUP remove the half-done folder at once. After a
# SIGKILL or a Bash timeout the leftover stays: the next copy, a rerun of chantier.sh on the worktree, and
# prune/weekly (every worktree, paused ones too) remove it, unless flock -n -x on the folder fails (a copy
# is still running: kept). status lists leftovers. weekly also clears `.deleting-*` (a killed pause, #563). The removal never happens while holding $T/lock.
#
# prune. Worktrees paused for SF_TEMPLATE_PRUNE_DAYS (default 3) days or more lose
# target/debug/incremental and target/release (deps kept). Never a held issue, a line-* worktree,
# a worktree without a record, or one whose cargo lock files are held. The list comes from
# `chantier.sh --status --json` (SF_TEMPLATE_STATUS_JSON: a file with that JSON, in tests).
#
# trim (#648). Deletes, in <worktree>/target/debug/build/<pkg>/<hash>/, the whole units of the workspace
# packages whose out/ holds a test binary that <json-log> does not list (nor an uplifted bin of debug/ shares); the log is the stdout of a no-op `cargo nextest run
# --workspace --no-run --cargo-message-format json` (or `cargo test --workspace --no-run --message-format
# json`). With --incremental, debug/incremental goes too. Never units of libraries or build scripts, nor release/.
# A worktree whose cargo build lock is held is kept (one line, exit 0). Reports the space freed from `df`
# of the volume before and after, never `du` (XFS reflink: du overcounts). Via scripts/template-sweep.py --trim.
#
# tmp-clean (#648). A git worktree whose branch is `tmp/<n>-*` and whose head is an ancestor of the head of the
# local branch `feature/<n>-*` is removed (`git worktree remove`, no --force: a dirty one is kept, one line)
# and its branch deleted (`git branch -d`; if git calls it unmerged into HEAD, `-D`, the ancestry having been
# checked against the feature branch). Anything else is never touched. With <n> only that package; weekly does
# all of them; test-all.sh does its own after a full green run.
#
# Seams: SF_TEMPLATE_DIR, SF_TEMPLATE_CARGO (the shim), SF_TEMPLATE_REF (default origin/main,
# else main), SF_TEMPLATE_MAX_KB, SF_TEMPLATE_WAIT_S (default 900), SF_DF_AVAIL_KB, SF_DISK_FLOOR_KB (workflow-lib.sh).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$here/workflow-lib.sh"

T="$(sf_template_dir)"
usage="usage: template-target.sh refresh | copy <worktree> | clear-stale <worktree> | prune | trim <worktree> <json-log> [--incremental] | tmp-clean [<n>] | weekly | status"
say() { echo "template: $*"; }
max_kb="${SF_TEMPLATE_MAX_KB:-83886080}"        # 80 GB

# The four refresh commands (cargo arguments), as the agents run them plus the JSON message format.
# No doc tests: cargo refuses `test --doc --no-run` (#526); rustdoc compiles them when they run,
# against the library artifacts these commands already build.
REFRESH_CMDS=(
    "nextest run --workspace --no-run --cargo-message-format json"
    "clippy --workspace --all-targets --message-format json"
    "build -p stokesforge-app --message-format json"
    "test -p stokesforge-app --release --lib --no-run --message-format json"
)

shim() { printf '%s\n' "${SF_TEMPLATE_CARGO:-$HOME/.local/share/stokesforge/cargo-queue/bin/cargo}"; }
size_kb() { du -sk "$1" | cut -f1; }
ref() {
    if [ -n "${SF_TEMPLATE_REF:-}" ]; then printf '%s\n' "$SF_TEMPLATE_REF"
    elif git -C "$(sf_main_dir)" rev-parse --verify -q origin/main > /dev/null; then echo origin/main
    else echo main; fi
}

# The state marker: line 1 `warm` or `cold`, line 2 the commit, present only while a refresh runs.
set_state() { printf '%s\n%s\n' "$1" "$2" > "$T/state"; }

build_all() {   # build_all <class>: run the four commands; the JSON of each in log/<i>.json
    local i=0 c cargo class="$1"
    cargo="$(shim)"
    rm -rf "$T/log"; mkdir -p "$T/log"
    for c in "${REFRESH_CMDS[@]}"; do
        i=$((i + 1))
        # shellcheck disable=SC2086
        ( cd "$T/src" && CARGO_TARGET_DIR="$T/target" SF_CARGO_QUEUE_CLASS="$class" "$cargo" $c \
            > "$T/log/$i.json" 2> "$T/log/$i.err" ) || { say "command $i failed: cargo $c (see $T/log/$i.err)"; return 1; }
    done
}

sweep() { python3 -I "$here/template-sweep.py" "$T/target" "$T"/log/*.json; }

refresh_once() {
    local commit tmp want old class
    commit="$(git -C "$(sf_main_dir)" rev-parse "$(ref)")"
    tmp="$(mktemp -d "$T/sync.XXXXXX")"
    git -C "$(sf_main_dir)" archive "$commit" | tar -x -C "$tmp"
    mkdir -p "$T/src"
    rsync -rlpc --delete "$tmp/" "$T/src/"
    rm -rf "$tmp"
    want="$(cd "$T/src" && rustc -vV)"
    # Warm (an existing target of the same toolchain: minutes) runs in the normal class `big`; cold
    # (no target, or the toolchain changed) in `low`: the old template is useless then, copies skip.
    class=big
    if [ -d "$T/target" ]; then
        old="$(tail -n +2 "$T/stamp" 2> /dev/null || true)"
        if [ "$old" != "$want" ]; then
            class=low
            set_state cold "$commit"
            say "toolchain changed (or no stamp): cargo clean, cold rebuild (class low)"
            ( cd "$T/src" && CARGO_TARGET_DIR="$T/target" "$(shim)" clean )
        fi
    else
        class=low
    fi
    if [ "$class" = big ]; then set_state warm "$commit"; else set_state cold "$commit"; fi
    say "refresh of $(echo "$commit" | cut -c1-8) ($([ "$class" = big ] && echo "warm, class big" || echo "cold, class low"))"
    build_all "$class" || return 1
    sweep || return 1
    if [ "$(size_kb "$T/target")" -gt "$max_kb" ]; then
        set_state cold "$commit"
        say "target above $((max_kb / 1024 / 1024)) GB after the sweep: cargo clean, cold rebuild (class low)"
        ( cd "$T/src" && CARGO_TARGET_DIR="$T/target" "$(shim)" clean )
        build_all low || return 1
        sweep || return 1
        if [ "$(size_kb "$T/target")" -gt "$max_kb" ]; then
            say "WARNING: still above the threshold after a clean build; raise SF_TEMPLATE_MAX_KB or free disk"
        fi
    fi
    printf '%s\n%s\n' "$commit" "$want" > "$T/stamp"
    say "ready at $(echo "$commit" | cut -c1-8), $(( $(size_kb "$T/target") / 1024 / 1024 )) GB"
}

cmd_refresh() {
    [ -x "$(shim)" ] || { say "the cargo queue shim is not installed ($(shim)); run scripts/cargo-queue-install.sh first" >&2; return 1; }
    mkdir -p "$T"
    exec 9> "$T/lock"
    if ! flock -n -x 9; then
        : > "$T/pending"
        if ! flock -n -x 9; then say "a refresh is running; it will do one more pass"; return 0; fi
    fi
    export PATH="$HOME/.cargo/bin:$PATH"       # a timer or a detached shell has no cargo of its own
    local rc=0
    trap 'rm -f "$T/state"' EXIT
    while :; do
        rm -f "$T/pending"
        refresh_once || { rc=$?; break; }
        [ -e "$T/pending" ] || break
        say "a refresh was asked meanwhile: one more pass"
    done
    return "$rc"
}

# A copy interrupted by SIGKILL (or a Bash timeout) leaves .target-copying. Remove it unless a copy still
# runs there: the running copy holds flock -x on the folder itself, so removing needs that same lock.
clear_stale_copy() {
    local d="$1/.target-copying"
    [ -e "$d" ] || return 0
    if flock -n -x "$d" rm -rf "$d"; then
        say "removed the leftover of an interrupted copy: $d"
    else
        say "kept $d: a copy is still running there"
    fi
}

# Leftover copy folders of every worktree (paused ones included, line-* excluded).
stale_dirs() {
    local d
    for d in "$(realpath -m "$(sf_wt_root)")"/*/.target-copying; do
        [ -e "$d" ] || continue
        case "$(basename "$(dirname "$d")")" in line-*) continue ;; esac
        echo "$d"
    done
}

cmd_copy() {
    local wt="${1:-}" tsize avail wait_s waited=""
    SECONDS=0
    [ -n "$wt" ] && [ -d "$wt" ] || { echo "$usage" >&2; return 2; }
    clear_stale_copy "$wt"      # outside $T/lock: removing 19 GB must never block a refresh
    if [ -e "$wt/.target-copying" ]; then return 0; fi
    if [ ! -d "$T/target" ] || [ ! -f "$T/stamp" ]; then
        say "none yet (scripts/template-target.sh refresh builds it): the first build in $wt is cold"; return 0
    fi
    if [ -e "$wt/target" ]; then say "skipped: $wt already has a target/"; return 0; fi
    exec 9>> "$T/lock"
    if ! flock -n -s 9; then
        # A refresh holds the lock. Cold rebuild: the old template is useless, do not wait. Warm: it
        # ends in minutes, so wait for it (flock -w, never a loop) and copy the fresh template.
        # The refresh is the only holder; this process never calls cargo while it waits.
        wait_s="${SF_TEMPLATE_WAIT_S:-900}"
        if [ "$(head -n 1 "$T/state" 2> /dev/null || echo warm)" = cold ]; then
            say "skipped: a cold rebuild of the template is running (the old one is useless), the first build in $wt is cold"; return 0
        fi
        say "waiting for the template refresh of $(sed -n 2p "$T/state" 2> /dev/null | cut -c1-8), at most $(( (wait_s + 59) / 60 )) min"
        if ! flock -w "$wait_s" -s 9; then
            say "skipped: the template refresh was still running after ${wait_s} s, the first build in $wt is cold"; return 0
        fi
        waited=" after waiting ${SECONDS}s"
        if [ ! -d "$T/target" ] || [ ! -f "$T/stamp" ]; then
            say "skipped: the template refresh left no usable template$waited, the first build in $wt is cold"; return 0
        fi
    fi
    tsize="$(size_kb "$T/target")"
    avail="$(sf_avail_kb "$wt")"
    if [ "$avail" -lt "$SF_DISK_FLOOR_KB" ]; then
        say "skipped: only $((avail / 1024 / 1024)) GB free, below the floor of $((SF_DISK_FLOOR_KB / 1024 / 1024)) GB, the first build in $wt is cold"
        return 0
    fi
    mkdir "$wt/.target-copying"
    exec 8< "$wt/.target-copying"
    flock -n -x 8      # the lock on the folder itself says "a copy is running here" (clear_stale_copy)
    trap 'kill "${cpid:-}" 2> /dev/null || true; wait 2> /dev/null || true; rm -rf "$wt/.target-copying"; exit 143' INT TERM HUP
    cp -a "$T/target/." "$wt/.target-copying/" &      # background + wait: a signal is handled at once
    cpid=$!
    if wait "$cpid" && mv "$wt/.target-copying" "$wt/target"; then
        trap - INT TERM HUP
        say "copied the target of $(head -n 1 "$T/stamp" | cut -c1-8) ($((tsize / 1024 / 1024)) GB, debug and release) into $wt/target$waited"
    else
        trap - INT TERM HUP
        rm -rf "$wt/.target-copying"
        say "the copy into $wt failed; the first build there is cold"
    fi
    exec 8<&-
}

# True when a cargo build holds a lock file of <worktree>/target.
build_running() {
    local lock held=1
    for lock in "$1"/target/.cargo-lock "$1"/target/*/.cargo-lock "$1"/target/*/.cargo-build-lock "$1"/target/*/.cargo-artifact-lock; do
        [ -e "$lock" ] || continue
        if ! flock -n -x "$lock" true 2> /dev/null; then held=0; fi
    done
    return "$held"
}

cmd_trim() {
    local wt="${1:-}" log="${2:-}" before after
    shift 2 2> /dev/null || true
    [ -d "$wt/target" ] && [ -f "$log" ] || { echo "$usage" >&2; return 2; }
    if build_running "$wt"; then say "kept $(basename "$wt"): build running"; return 0; fi
    before="$(df --output=avail -k "$wt/target" | tail -n 1 | tr -d ' ')"
    python3 -I "$here/template-sweep.py" --trim "$@" "$wt/target" "$log" || return $?
    after="$(df --output=avail -k "$wt/target" | tail -n 1 | tr -d ' ')"
    say "trim $(basename "$wt"): $(( (after - before) / 1024 )) MB freed on the volume (df)"
}

cmd_prune() {
    local json days name wt p held lock status_json d
    while IFS= read -r d; do
        [ -n "$d" ] || continue
        clear_stale_copy "$(dirname "$d")"
    done < <(stale_dirs)
    days="${SF_TEMPLATE_PRUNE_DAYS:-3}"
    if [ -n "${SF_TEMPLATE_STATUS_JSON:-}" ]; then status_json="$(cat "$SF_TEMPLATE_STATUS_JSON")"
    else status_json="$(cd "$(sf_main_dir)" && "$here/chantier.sh" --status --json)"; fi
    json="$(printf '%s' "$status_json" | python3 -I -c '
import json, sys
d = json.load(sys.stdin)
days = int(sys.argv[1])
for p in d.get("paused", []):
    if p.get("days", 0) >= days:
        for w in p.get("worktrees", []):
            if not w.startswith("line-"):
                print(w)
' "$days")"
    local root
    root="$(realpath -m "$(sf_wt_root)")"
    while IFS= read -r name; do
        [ -n "$name" ] || continue
        wt="$root/$name"
        [ -d "$wt/target" ] || continue
        if build_running "$wt"; then say "kept $name: a cargo build is running there"; continue; fi
        for p in "$wt"/target/debug/incremental "$wt"/target/release; do
            [ -e "$p" ] || continue
            rm -rf "$p"
        done
        say "pruned $name (paused $days days or more): incremental and release removed"
    done <<< "$json"
}

# #563: `chantier.sh --pause` renames target/ to ../_stokesforge/.deleting-feature<n>-<pid> before the long delete;
# a kill leaves it. Removed here unless its process still lives.
sweep_deleting() {
    local d pid
    for d in "$(realpath -m "$(sf_wt_root)")"/.deleting-*; do
        [ -e "$d" ] || continue
        pid="${d##*-}"
        if [[ "$pid" =~ ^[0-9]+$ ]] && kill -0 "$pid" 2> /dev/null; then continue; fi
        rm -rf "$d" && say "removed the leftover of an interrupted pause: $d"
    done
}

# Merged temporary worktrees (#648): see the header.
cmd_tmp_clean() {
    local only="${1:-}" main path head branch n feat
    main="$(sf_main_dir)"
    [ -z "$only" ] || [[ "$only" =~ ^[0-9]+$ ]] || { echo "$usage" >&2; return 2; }
    while IFS=$'\t' read -r path head branch; do
        [ -n "$path" ] || continue
        [[ "$branch" =~ ^refs/heads/tmp/([0-9]+)- ]] || continue
        n="${BASH_REMATCH[1]}"
        [ -z "$only" ] || [ "$only" = "$n" ] || continue
        feat="$(git -C "$main" for-each-ref --format='%(refname)' "refs/heads/feature/$n-*" | head -n 1)"
        [ -n "$feat" ] || continue
        git -C "$main" merge-base --is-ancestor "$head" "$feat" 2> /dev/null || continue
        if ! git -C "$main" worktree remove "$path" 2> /dev/null; then
            say "kept $path: its worktree is dirty or locked (tmp/$n is merged into ${feat#refs/heads/})"
            continue
        fi
        git -C "$main" branch -d "${branch#refs/heads/}" > /dev/null 2>&1 \
            || git -C "$main" branch -D "${branch#refs/heads/}" > /dev/null 2>&1 || true
        say "removed the merged temporary worktree $(basename "$path") and branch ${branch#refs/heads/}"
    done < <(git -C "$main" worktree list --porcelain | awk -v OFS='\t' '
        /^worktree /{ if (p != "") print p, h, b; p = substr($0, 10); h = ""; b = "" }
        /^HEAD /{ h = $2 }
        /^branch /{ b = $2 }
        END { if (p != "") print p, h, b }')
}

cmd_weekly() {
    cmd_prune || true
    cmd_tmp_clean || true
    sweep_deleting
    if [ -d "$T/target" ] && [ "$(size_kb "$T/target")" -gt "$max_kb" ]; then
        say "template above the threshold: refresh"
        cmd_refresh
    fi
}

cmd_status() {
    local d
    while IFS= read -r d; do
        [ -n "$d" ] || continue
        if flock -n -x "$d" true; then say "leftover of an interrupted copy: $d (weekly or the next copy removes it)"
        else say "copy running: $d"; fi
    done < <(stale_dirs)
    if [ ! -d "$T" ]; then say "none ($T)"; return 0; fi
    say "dir $T"
    [ -f "$T/stamp" ] && say "commit $(head -n 1 "$T/stamp"), $(sed -n 's/^release: //p' "$T/stamp"), $(( $(size_kb "$T/target") / 1024 / 1024 )) GB (threshold $((max_kb / 1024 / 1024)) GB)" \
        || say "no stamp (never built, or a refresh is in progress)"
    if [ -f "$T/lock" ] && ! flock -n -x "$T/lock" true; then say "a refresh is running"; fi
    [ ! -e "$T/pending" ] || say "a refresh is pending"
}

case "${1:-}" in
refresh) cmd_refresh ;;
copy) shift; cmd_copy "${1:-}" ;;
clear-stale) shift; [ -d "${1:-}" ] || { echo "$usage" >&2; exit 2; }; clear_stale_copy "$1" ;;
prune) cmd_prune ;;
trim) shift; cmd_trim "$@" ;;
tmp-clean) shift; cmd_tmp_clean "${1:-}" ;;
weekly) cmd_weekly ;;
status) cmd_status ;;
*) echo "$usage" >&2; exit 2 ;;
esac
