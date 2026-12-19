#!/usr/bin/env bash
# Start a work package from the current Claude session (#413, #417).
#
#   scripts/chantier.sh [--dry-run] <issue-number>...
#
# Run BY the orchestrator, in the current session, from the main checkout (the
# user starts plain `claude` or does `/clear`, then types `lance #<n>`). It starts
# no session. For each issue, if ../_stokesforge/feature<n> is missing, creates it
# from an up-to-date origin/main on branch feature/<n>-<slug> (slug from the GitLab
# title; no upstream tracking, so `main` is never the upstream), then CLAIMS the
# issue for this session with scripts/suivi.py (#441).
#
# Resume (#563): when a branch of the issue already exists (a paused package: local `feature/<n>-*`, else
# origin's, found by `feature/<n>-`, never `feature/<n>b-*` and never a recomputed slug: the issue may have been
# retitled), the worktree is recreated from it instead of from a new branch: local only: as it is; origin only:
# a local branch from it, no upstream; both: the local one, fast-forwarded when behind origin (kept when ahead,
# refused when diverged). The base (origin/main or origin/<line>) is then merged into the branch ONCE; on a
# conflict the merge is aborted, the branch is untouched and the briefing names the conflicting files for the
# agent to merge. A branch already merged (an ancestor of the base AND a `Merge #<n>:` commit there) is refused.
# A package's `--start` of a sub-issue whose branch exists resumes the same way; the briefing lists such a
# sub-issue without a folder as "paused, --start resumes". Refusals come before anything is created.
# No branch: a new one from the base, as always. The recreation itself is sf_recreate_wt (workflow-lib.sh).
#
# Colours live in ../_stokesforge/.suivi, one record per issue (scripts/suivi.py;
# its header states the rule). An issue holds its colour while an agent session
# owns it, a QCM of the issue is open or a trial entry awaits the user; otherwise
# it is paused: colour free, worktree kept. A rerun (after /clear) finds the same
# worktree, becomes the new owner and gets the previous colour back if it is still
# free, else the first free of the six squares. The other worktrees of the issue
# (feature426b, feature426d, ...) share the colour of its record.
# Then prints a short briefing for the agent: the tag "<square> #<n> <short name>"
# of each issue, its worktree and branch, and the steps to follow.
#
# Short name: the first 3 words of the title, in the issue's own language. Several
# issues: one worktree each, one session. Seven work packages cannot run at once:
# with the six colours held the script refuses with a message and a non-zero exit.
#
# Work package with sub-issues (#419): if open issues name an issue as their
# parent ("Parent: #N", "Sous-ticket du chantier #N", "Suite du chantier #N",
# "sub-issue of #N", or a title ending "(#N)", any case), the issue is a PACKAGE.
# The briefing lists its sub-issues in the order the parent's description first
# mentions them (then by number): that list is the second card of the single start
# form (the first is the understanding card). No worktree is created for the package itself: after the form, run
#   scripts/chantier.sh <parent> --start <sub-issue>
# once per sub-issue, when it starts (parallel ones may share a call). One colour
# per package (the record of the parent); every sub-issue worktree gets it. Between
# two sub-issues the package keeps it only while a session owns the parent (the
# claim made by `lance #<parent>`); after /clear or a crash it is paused like any
# issue. The tag is "<square> #<parent> › #<sub> <name>" while a sub-issue is in
# progress.
#   scripts/chantier.sh --done <parent>
# marks the package finished after the last merge (refused while a worktree of the
# package exists).
#   scripts/chantier.sh [--dry-run] --pause <n> [--note "<text>"]
# FULL PAUSE (#563), the default: the work is saved on origin and the machine is freed. In this order, each step
# rerunnable after a kill: (1) every check, one line per reason, nothing done when one fails: a dirty tree, an
# untracked file, an ignored file outside the allow-list (target, .target-copying, __pycache__, vendor/python/
# extracted, vendor/smithay-clipboard/Cargo.lock, dist, manual/book, vendor/uv downloads), a detached HEAD, a
# merge or rebase in progress, another live owner, a running cargo or any process in the folder, a live deliver
# run, a call from inside the folder, a branch diverged from (or behind) origin, sibling folders (feature<n>b,
# tmp/<n>-*), no origin; (2) the branch is pushed to origin (explicit refspec, --no-follow-tags, never forced,
# no upstream) and must read back at the local head; (3) one comment on the issue (branch, head, commits ahead
# of the base, the open entries and forms, entries citing feature<n>/ paths, "resume with lance #<n>", plus
# --note); glab failing prints it and keeps it in <suivi dir>/pause-comments/<n>.md; (4) `suivi.py pause
# --full`: owner dropped, colour freed even with an entry or a form open (they stay in « En attente »), `paused`
# recorded, a stored merge message dropped; (5) the worktree is removed last (target/ renamed aside, `git
# worktree remove` without --force, then the renamed folder deleted). The local branch stays. A package pauses
# every sub-issue folder the same way (all checked first), then its record; one sub alone leaves the package its
# colour.
#   scripts/chantier.sh --pause <n> --keep
# the older pause: drops the owner of any issue or package; its colour is freed unless a QCM or a trial holds it;
# worktrees are kept (a package: refused while one of its worktrees exists). A later claim takes the previous colour
# back if free.
# Resume is `chantier.sh <n>` (lance #<n>): the folder is recreated from the branch, the base merged once, the
# colour taken back if free, `paused` cleared LAST. During a pause scripts/try.sh <n> recreates the folder for a trial
# (marker in its git dir); `chantier.sh --tidy-trial <n>` removes such a folder once every entry is answered, and
# refuses (the folder stays) unless: marker, issue paused, no entry todo, HEAD at the paused head, clean tree, no
# process in it. The service starts it when the last entry is answered; try.sh calls it when the app exits.
#
# Colours (#441):
#   scripts/chantier.sh --status [--json]
# is `scripts/suivi.py status`: the six colours, free or held (issue, why held,
# worktrees, since, days), then paused issues and worktrees without a record.
#   scripts/chantier.sh [--dry-run] [--no-trial] --release <n>|<n><letters>
# from the main checkout on `main`: refuses an issue with no trial entry
# (`scripts/suivi.py test add`) unless --no-trial (#441, V2), then removes ONE merged, clean worktree
# (feature<n>, feature426b, ...) and its merged local branch (never --force, never
# -D), then prints ONE line saying whether the colour is free or still held; the
# issue is marked done when its last worktree goes and nothing holds it. Ignored files follow the
# --pause allow-list (sf_ignored_ok, #653): any other ignored file is named and refuses.
#
# Integration line (#480): an issue carrying the GitLab label `ligne-<line>` (e.g. `ligne-PostV1.1`;
# `declared_line`, the one function that reads it) gets its
# worktree from origin/<line> instead of origin/main, and its record carries `line` (suivi.py claim
# --line; a rerun without the declaration puts it back on main). A sub-issue takes its parent's
# line. An unknown line (no origin/<line>) is refused before anything is created, never replaced
# by main. `--release` of a line issue tests the merge against the line and deletes the branch from
# the line worktree (../_stokesforge/line-<line>, scripts/line.sh create).
#
# Template target (#523): a worktree created here gets a copy of the template target of main
# (scripts/template-target.sh copy; one briefing line says copied or why not; it never fails the run).
# A rerun on an existing worktree removes the leftover of an interrupted copy (#528; kept while a copy still
# runs there); only if one was removed and there is no target/, the copy is redone. Other reruns never copy.
# The copy can wait up to 900 s for a template refresh: run this in the background while one runs.
#
# Test seams: SF_ISSUE_LINE_<n> (the declared line of issue <n>), SF_ISSUE_TITLE_<n> (or SF_ISSUE_TITLE for any issue) replaces the
# `glab issue view` lookup; SF_ISSUES_JSON (a file with the JSON of `glab issue
# list`) replaces the sub-issue search, SF_ISSUE_BODY_<n> the parent's description;
# SF_NO_FETCH=1 skips `git fetch`, SF_TODAY=YYYY-MM-DD fixes today, SF_SUIVI_DIR
# moves the state folder. --dry-run creates nothing and prints what it would create
# (or remove, pause).
set -euo pipefail
. "$(dirname "$0")/workflow-lib.sh"
suivi() { python3 -I "$(dirname "$0")/suivi.py" "$@"; }

usage="usage: chantier.sh [--dry-run] [--start <sub-issue>]... <issue-number>... | --done <parent> | --pause <n> [--keep] [--note <text>] | --tidy-trial <n> | [--no-trial] --release <n>[<letters>] | --status [--json]"
dry=0
issues=()
starts=()
done_parent=""
pause_n=""
release_name=""
no_trial=0
keep=0
note=""
tidy_n=""
status=0
json=0
while [ "$#" -gt 0 ]; do
    case "$1" in
    --dry-run) dry=1 ;;
    --keep) keep=1 ;;
    --note) [ "$#" -ge 2 ] || { echo "$usage" >&2; exit 2; }; note="$2"; shift ;;
    --start | --done | --pause | --tidy-trial)
        case "${2:-}" in *[!0-9]* | '') echo "$usage" >&2; exit 2 ;; esac
        case "$1" in
        --start) starts+=("$2") ;;
        --done) done_parent="$2" ;;
        --tidy-trial) tidy_n="$2" ;;
        *) pause_n="$2" ;;
        esac
        shift ;;
    --release)
        [[ "${2:-}" =~ ^[0-9]+[a-z]*$ ]] || { echo "$usage" >&2; exit 2; }
        release_name="$2"
        shift ;;
    --no-trial) no_trial=1 ;;
    --status) status=1 ;;
    --json) json=1 ;;
    -h | --help) sed -n '2,/^set -euo/p' "$0" | sed '$d'; exit 0 ;;
    *[!0-9]* | '') echo "$usage" >&2; exit 2 ;;
    *) issues+=("$1") ;;
    esac
    shift
done
[ "$json" = 0 ] || [ "$status" = 1 ] || { echo "$usage" >&2; exit 2; }
[ "${#issues[@]}" -gt 0 ] || [ -n "$done_parent$pause_n$release_name$tidy_n" ] || [ "$status" = 1 ] \
    || { echo "$usage" >&2; exit 2; }

main="$(sf_main_dir)"
root="$(realpath -m "$(sf_wt_root)")"

title_of() {
    local var="SF_ISSUE_TITLE_$1"
    if [ -n "${!var:-}" ]; then printf '%s\n' "${!var}"; return; fi
    if [ -n "${SF_ISSUE_TITLE:-}" ]; then printf '%s\n' "$SF_ISSUE_TITLE"; return; fi
    glab issue view "$1" -F json | python3 -c 'import json,sys; print(json.load(sys.stdin)["title"])'
}

# "Fix axis label: wrong side" -> "fix-axis-label" (at most 40 characters).
slug_of() {
    printf '%s' "$1" | tr '[:upper:]' '[:lower:]' | sed 's/[^a-z0-9]\{1,\}/-/g; s/^-//; s/-$//' \
        | cut -c1-40 | sed 's/-$//'
}

# Short name: the title up to the first colon or dash, then its first 3 words,
# without a trailing small word ("Frames follow the" reads "Frames follow").
# $2 = maximum number of words (default 3).
short_of() {
    # The small-word list is English and French: issue titles may be French.
    printf '%s' "$1" | sed 's/ *[:—] .*//; s/ - .*//' | awk -v max="${2:-3}" '
        # lang: fr
        BEGIN { split("the a an of to in on for and with by at from de la le les des du et à au aux en un une pour par sur", w, " "); for (k in w) small[w[k]] = 1 }
        { n = (NF < max) ? NF : max; while (n > 1 && (tolower($n) in small)) n--; s = $1; for (i = 2; i <= n; i++) s = s " " $i; print s }'
}

# A one-word prefix before a colon is a domain ("Workflow: every message…"):
# keep it and add the first words after the colon, so the name says something.
name_of() {
    local head rest
    head="$(short_of "$1")"
    case "$1" in
    *:*) rest="${1#*:}" ;;
    *) rest="" ;;
    esac
    if [ -n "$rest" ] && [ "$(printf '%s' "$head" | wc -w)" -eq 1 ]; then
        printf '%s %s\n' "$head" "$(short_of "$(printf '%s' "$rest" | sed 's/^ *//')" 2)"
    else
        printf '%s\n' "$head"
    fi
}

reserved=""   # colours promised earlier in this dry run
line_cache="$(mktemp -d)"   # declared lines already read from GitLab in this run
trap 'rm -rf "$line_cache"' EXIT
used_lines=""  # integration lines of the issues started in this run (briefing)

# The integration line issue $1 is declared on, empty for `main`. THE one place that learns it (#480):
# the GitLab label `ligne-<line>` on the issue (e.g. `ligne-PostV1.1`), read from the same
# `glab issue view -F json` as the title. Test seams: SF_ISSUE_LINE_<n> (set, even empty, it answers),
# and no GitLab read at all when the title comes from a seam (SF_ISSUE_TITLE_<n> / SF_ISSUE_TITLE).
# A failed read is a refusal, never a quiet `main`.
declared_line() {
    local var="SF_ISSUE_LINE_$1" tvar="SF_ISSUE_TITLE_$1" json found
    if [ -n "${!var+x}" ]; then printf '%s\n' "${!var}"; return; fi
    if [ -f "$line_cache/$1" ]; then cat "$line_cache/$1"; return; fi
    if [ -n "${!tvar:-}" ] || [ -n "${SF_ISSUE_TITLE:-}" ]; then printf '\n'; return; fi
    json="$(glab issue view "$1" -F json)" || { echo "chantier: cannot read the labels of #$1 on GitLab; nothing created" >&2; exit 1; }
    found="$(printf '%s' "$json" | python3 -I -c '
import json, sys
labels = json.load(sys.stdin).get("labels") or []
lines = sorted({l[len("ligne-"):] for l in labels if isinstance(l, str) and l.startswith("ligne-") and len(l) > 6})
print(" ".join(lines))')" || { echo "chantier: cannot read the labels of #$1; nothing created" >&2; exit 1; }
    case "$found" in
    *" "*) echo "chantier: #$1 carries several ligne-* labels ($found); keep one; nothing created" >&2; exit 1 ;;
    esac
    printf '%s\n' "$found" | tee "$line_cache/$1"
}

# Line of issue $1 (own declaration, else its parent's $2); refuses a bad name or a missing branch.
line_for() {
    local ln
    # a sub-issue follows its parent and reads no label of its own
    ln="$(declared_line "${2:-$1}")" || exit 1
    [ -z "$ln" ] || [ "$ln" = main ] || {
        [[ "$ln" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || { echo "chantier: not a line name: $ln; nothing created" >&2; exit 1; }
        git -C "$main" rev-parse --verify -q "refs/remotes/origin/$ln" > /dev/null \
            || { echo "chantier: #$1 is declared on the line $ln, but origin/$ln does not exist (scripts/line.sh create $ln); nothing created" >&2; exit 1; }
        printf '%s\n' "$ln"
        return 0
    }
    printf '\n'
}

# Open sub-issues of issue $1, one "<number><TAB><title>" line each, in the order
# the parent's description first mentions them, then by number (#419).
children_of() {
    local n="$1" list body var tmpf
    var="SF_ISSUE_BODY_$n"
    tmpf="$(mktemp)"
    if [ -n "${SF_ISSUES_JSON:-}" ]; then
        list="$SF_ISSUES_JSON"
    else
        list="$tmpf"
        # Every open issue, page by page (100 per page), merged into one JSON list.
        python3 -I - "$list" << 'PY' || echo '[]' > "$list"
import json, subprocess, sys
out, page = [], 1
while True:
    r = subprocess.run(["glab", "issue", "list", "--per-page", "100", "--page", str(page), "-O", "json"],
                       capture_output=True, text=True)
    if r.returncode != 0:
        break
    try:
        batch = json.loads(r.stdout or "[]")
    except ValueError:
        break
    out += batch
    if len(batch) < 100:
        break
    page += 1
json.dump(out, open(sys.argv[1], "w"))
PY
    fi
    if [ -n "${!var+x}" ]; then body="${!var}"
    elif [ -n "${SF_ISSUES_JSON:-}" ]; then body=""
    else
        body="$(glab issue view "$n" -F json 2> /dev/null \
            | python3 -c 'import json,sys; print(json.load(sys.stdin).get("description") or "")' 2> /dev/null || true)"
    fi
    SF_PARENT_BODY="$body" python3 -I - "$n" "$list" << 'PY'
import json, os, re, sys
n, path = sys.argv[1], sys.argv[2]
body = os.environ.get("SF_PARENT_BODY", "")
try:
    issues = json.load(open(path))
except Exception:
    issues = []
# Case-insensitive; "(?!\d)" so that #2170 never matches #217.
# lang: fr
refs = [r"parent\s*:\s*#%s(?!\d)", r"sous-ticket\s+(?:du\s+chantier\s+|de\s+)#%s(?!\d)",
        r"suite\s+du\s+chantier\s+#%s(?!\d)", r"sub-issue\s+of\s+#%s(?!\d)"]
pats = [re.compile(r % n, re.I) for r in refs]
title_pat = re.compile(r"\(#%s\)\s*$" % n)
found = []
for it in issues:
    iid = str(it.get("iid", ""))
    if not iid or iid == n or it.get("state", "opened") != "opened":
        continue
    title, desc = it.get("title") or "", it.get("description") or ""
    # Text in backticks is quoted (an example, a command), never a parent link.
    desc = re.sub(r"```.*?```", " ", desc, flags=re.S)
    desc = re.sub(r"`[^`\n]*`", " ", desc)
    if any(p.search(desc) or p.search(title) for p in pats) or title_pat.search(title.strip()):
        found.append((iid, title.replace("\t", " ").replace("\n", " ")))
def rank(item):
    m = re.search(r"#%s(?!\d)" % item[0], body)
    return (m.start() if m else len(body) + 1, int(item[0]))
for iid, title in sorted(found, key=rank):
    print(f"{iid}\t{title}")
PY
    rm -f "$tmpf"
}

if [ "$status" = 1 ]; then
    if [ "$json" = 1 ]; then suivi status --json; else suivi status; fi
    exit $?
fi

# --release <name>: one merged, clean worktree and its merged local branch (#441).
# Every condition is checked before anything is removed. The colour line comes from suivi.py.
release_wt() {
    local name="$1" wt="$root/feature$1" known top branch ref issue dirty ignored
    known="$(sf_worktrees)"   # (not piped into grep -q: pipefail + SIGPIPE)
    if ! grep -qxF "$wt" <<< "$known" && ! grep -qxF "$(realpath -m "$wt")" <<< "$known"; then
        echo "release: no worktree $wt" >&2
        return 1
    fi
    top="$(realpath "$(git rev-parse --show-toplevel)")"
    if [ "$top" != "$(realpath "$main")" ]; then
        echo "release: run it from the main checkout ($main), not from $top" >&2
        return 1
    fi
    local line target lwt="" pl
    issue="$(sf_issue_of "$wt")"
    line="$(sf_line_of "$issue")"
    target=HEAD
    if [ "$line" = main ]; then
        if [ "$(git -C "$main" symbolic-ref --short HEAD 2> /dev/null)" != main ]; then
            echo "release: the main checkout is not on the branch main" >&2
            return 1
        fi
    else
        # A line issue is tested against its line, whatever the main checkout has out (#480).
        lwt="$(sf_line_dir "$line")"
        if ! git -C "$lwt" rev-parse --git-dir > /dev/null 2>&1 \
            || [ "$(git -C "$lwt" symbolic-ref --short HEAD 2> /dev/null)" != "$line" ]; then
            echo "release: #$issue is on the line $line, but $lwt is not its worktree (scripts/line.sh create $line); nothing removed" >&2
            return 1
        fi
        target="refs/heads/$line"
    fi
    branch="$(git -C "$wt" symbolic-ref --short HEAD 2> /dev/null || true)"
    ref="${branch:-$(git -C "$wt" rev-parse HEAD)}"
    if ! git -C "$main" merge-base --is-ancestor "$ref" "$target"; then
        echo "release: ${branch:-HEAD of $wt} is not merged into $line; nothing removed" >&2
        return 1
    fi
    dirty="$(git -C "$wt" status --porcelain)"
    if [ -n "$dirty" ]; then
        printf 'release: %s has modified or untracked files, nothing removed:\n%s\n' "$wt" "$dirty" >&2
        return 1
    fi
    # The same allow-list as --pause (sf_ignored_ok): build output, caches, regenerable downloads such as vendor/uv (#653).
    ignored=""
    while IFS= read -r pl; do
        case "$pl" in
        '!! '*) sf_ignored_ok "${pl#!! }" || ignored="${ignored:+$ignored$'\n'}$pl" ;;
        esac
    done < <(git -C "$wt" status --porcelain --ignored=matching)
    if [ -n "$ignored" ]; then
        printf 'release: %s has ignored files outside the allow-list (sf_ignored_ok, scripts/workflow-lib.sh), nothing removed:\n%s\n' "$wt" "$ignored" >&2
        return 1
    fi
    # V2 (#441): every delivered issue has at least one trial entry, unless --no-trial.
    if [ "$no_trial" = 0 ] && [ -z "$(suivi test list --issue "$issue")" ]; then
        echo "release: #$issue has no trial entry (scripts/suivi.py test add); add one, or pass --no-trial; nothing removed" >&2
        return 1
    fi
    if [ "$dry" = 1 ]; then
        echo "would run: git worktree remove $wt"
        [ -z "$branch" ] || echo "would run: git branch -d $branch"
        return 0
    fi
    git -C "$main" worktree remove "$wt" > /dev/null || return 1
    # `branch -d` tests against the HEAD of the checkout it runs in: the line worktree for a line issue.
    if [ -n "$branch" ]; then git -C "${lwt:-$main}" branch -d "$branch" > /dev/null || return 1; fi
    suivi release-line "$issue" --mark-done
    [ "$line" = main ] || return 0   # a line merge closes nothing: no "stays open" warning (#480)
    # #467: an issue left open on purpose must have declared its wait (local git and files only).
    local merge_msg
    merge_msg="$(git -C "$main" log HEAD --first-parent --grep="^Merge #$issue:" --format=%B -n 1)"
    if [ -n "$merge_msg" ] && ! grep -qiE "\\b(clos(e|es|ed)|fix(es|ed)?|resolv(e|es|ed)) +#$issue\\b" <<< "$merge_msg" \
        && [ ! -f "${SF_SUIVI_DIR:-$root/.suivi}/tagwait/$issue.json" ]; then
        echo "release: warning: #$issue stays open (its merge does not close it) and no wait is declared; if a tag proves it: scripts/suivi.py tag-wait $issue rc|final" >&2
    fi
}

if [ -n "$release_name" ]; then
    release_wt "$release_name" || exit 1
    exit 0
fi

# Worktrees of a package (itself or a sub-issue), one path per line.
package_worktrees() {
    local members wt i
    members=" $(suivi members "$1") "
    sf_worktrees | while read -r wt; do
        [ -n "$wt" ] || continue
        i="$(sf_issue_of "$wt")"
        case "$members" in *" $i "*) printf '%s\n' "$wt" ;; esac
    done
}

# --pause <n> --keep: drop the owner of any issue or package; the worktrees stay.
if [ -n "$pause_n" ] && [ "$keep" = 1 ]; then
    if suivi is-package "$pause_n"; then
        left="$(package_worktrees "$pause_n" | paste -sd' ' -)"
        if [ -n "$left" ]; then
            echo "package #$pause_n still has worktrees: $left (merge and remove them first)" >&2
            exit 1
        fi
    fi
    if [ "$dry" = 1 ]; then
        echo "would pause #$pause_n: drop its owner, keep its worktrees and sub-issue list"
        exit 0
    fi
    suivi pause "$pause_n"
    exit $?
fi

suivi_state_dir() { printf '%s\n' "${SF_SUIVI_DIR:-$root/.suivi}"; }

# Head recorded for the folder of issue $1 by its pause, empty when none.
paused_head_of() {
    suivi paused-info "$1" 2> /dev/null | python3 -I -c '
import json, sys
try:
    d = json.load(sys.stdin)
except ValueError:
    sys.exit(0)
for w in d.get("worktrees", []):
    if w.get("dir") == sys.argv[1]:
        print(w.get("head", ""))' "feature$1" || true
}

# --pause <n> (full, #563): see the header. Every check first; nothing is done when one fails.
pause_full() {
    local n="$1" members m wt wts=() reasons=() r b h rel base line text f out sib
    local inside
    members="$(suivi members "$n")"
    for m in $members; do
        [ -f "$(suivi_state_dir)/issues/$m.json" ] || [ "$m" != "$n" ] || { echo "pause: no record of #$n (nothing to pause)" >&2; return 1; }
    done
    while IFS= read -r wt; do [ -z "$wt" ] || wts+=("$wt"); done < <(package_worktrees "$n")
    git -C "$main" remote | grep -qx origin || reasons+=("no remote named origin: nothing to push to")
    suivi is-package "$n" || [ "${#wts[@]}" -gt 0 ] || reasons+=("no worktree for #$n (use --keep to drop the owner only)")
    for m in $members; do
        out="$(suivi owner-check "$m" 2>&1)" || reasons+=("$(printf '%s' "$out" | tr '\n' ' ')")
        if suivi deliver-live "$m" 2> /dev/null; then reasons+=("a deliver run of #$m is live"); fi
        for sib in "$root"/tmp/"$m"-*; do [ ! -e "$sib" ] || reasons+=("sibling folder $sib (remove it first)"); done
    done
    for wt in "${wts[@]}"; do
        [[ "$(basename "$wt")" =~ ^feature[0-9]+$ ]] || { reasons+=("sibling worktree $wt (merge and remove it first)"); continue; }
        inside="$(realpath -m "$PWD")"
        case "$inside" in "$(realpath -m "$wt")" | "$(realpath -m "$wt")"/*) reasons+=("called from inside $wt: run it from the main checkout") ;; esac
        while IFS= read -r r; do [ -z "$r" ] || reasons+=("$r"); done < <(sf_wt_problems "$wt")
        b="$(git -C "$wt" symbolic-ref -q --short HEAD || true)"
        if [ -n "$b" ]; then
            [ -n "${SF_NO_FETCH:-}" ] || git -C "$main" fetch -q origin "$b" 2> /dev/null || true
            rel="$(sf_branch_relation "$b")"
            case "$rel" in
            diverged) reasons+=("$b and origin/$b have diverged (never forced): reconcile them by hand") ;;
            behind) reasons+=("origin/$b has commits $b lacks: fast-forward $b first") ;;
            esac
        fi
    done
    if [ "${#reasons[@]}" -gt 0 ]; then
        for r in "${reasons[@]}"; do echo "pause: $r" >&2; done
        echo "pause: refused, nothing done" >&2
        return 1
    fi
    if [ "$dry" = 1 ]; then
        for wt in "${wts[@]}"; do
            b="$(git -C "$wt" symbolic-ref --short HEAD)"
            echo "would push $b to origin, comment on the issue, record the pause, then remove $wt (the local branch stays)"
        done
        echo "would record the pause of #$n and free its colour"
        return 0
    fi
    # (2) push every branch, then check origin reads back the local head
    for wt in "${wts[@]}"; do
        b="$(git -C "$wt" symbolic-ref --short HEAD)"; h="$(git -C "$wt" rev-parse HEAD)"
        git -C "$wt" push -q --no-follow-tags origin "refs/heads/$b:refs/heads/$b" \
            || { echo "pause: the push of $b was refused; nothing removed, owner and colour untouched" >&2; return 1; }
        r="$(git -C "$main" ls-remote origin "refs/heads/$b" | cut -f1)"
        [ "$r" = "$h" ] || { echo "pause: origin does not show $b at $h after the push; nothing removed" >&2; return 1; }
        git -C "$main" update-ref "refs/remotes/origin/$b" "$h" 2> /dev/null || true
    done
    # (3) the comment, (4) the record, (5) the removal, one folder at a time
    for wt in "${wts[@]}"; do
        m="$(sf_issue_of "$wt")"; b="$(git -C "$wt" symbolic-ref --short HEAD)"; h="$(git -C "$wt" rev-parse HEAD)"
        line="$(sf_line_of "$m")"; base=origin/main; [ "$line" = main ] || base="origin/$line"
        if [ "$(paused_head_of "$m")" != "$h" ]; then   # a rerun after a kill does not comment twice
            text="Paused #$m: branch \`$b\` at \`$h\`, $(git -C "$wt" rev-list --count "$base..$h" 2> /dev/null || echo '?') commit(s) ahead of $base. Pushed to origin; the local branch is kept.
$(suivi pause-summary "$m" 2> /dev/null)${note:+
$note}
Resume with \`lance #$m\`."
            post_pause_comment "$m" "$text"
        fi
        suivi pause "$m" --full --removed "feature$m:$b:$h" || return 1
        out="$(sf_wt_problems "$wt")"
        [ -z "$out" ] || { echo "pause: $wt changed since the checks, kept (rerun the pause):" >&2; echo "$out" >&2; return 1; }
        sf_remove_wt "$wt" || { echo "pause: could not remove $wt (never forced); rerun the pause" >&2; return 1; }
        echo "removed $wt; branch $b kept (local and origin)"
    done
    if [ "${#wts[@]}" -eq 0 ]; then
        post_pause_comment "$n" "Paused #$n (no folder to remove). Resume with \`lance #$n\`.${note:+
$note}"
    fi
    if suivi is-package "$n"; then suivi pause "$n" --full; fi
}

# One comment on GitLab; when glab fails the text is printed and kept in the suivi folder, the pause goes on.
post_pause_comment() {
    local m="$1" text="$2" f
    if glab issue note "$m" -m "$text" > /dev/null 2>&1; then return 0; fi
    f="$(suivi_state_dir)/pause-comments/$m.md"
    mkdir -p "$(dirname "$f")"
    printf '%s\n' "$text" > "$f"
    echo "pause: glab could not post the comment on #$m; text kept in $f:" >&2
    printf '%s\n' "$text" >&2
}

if [ -n "$pause_n" ]; then
    pause_full "$pause_n" || exit 1
    exit 0
fi

# --tidy-trial <n> (#563): remove the folder try.sh recreated for a trial during a pause. Refuses (exit 1, folder kept)
# unless every condition holds; a changed file or a moved head is recorded for the page.
tidy_trial() {
    local n="$1" wt="$root/feature$1" mk problems head want
    [ -d "$wt" ] || { echo "tidy: no folder $wt; nothing to do"; return 0; }
    mk="$(sf_trial_marker "$wt")"
    [ -f "$mk" ] || { echo "tidy: $wt is not a pause-trial folder; kept" >&2; return 1; }
    suivi paused "$n" || { echo "tidy: #$n is not paused; kept" >&2; return 1; }
    [ "$(suivi trial-todo "$n")" = 0 ] || { echo "tidy: an entry of #$n is still to try; kept" >&2; return 1; }
    case "$(realpath -m "$PWD")" in "$(realpath -m "$wt")" | "$(realpath -m "$wt")"/*) echo "tidy: called from inside $wt; kept" >&2; return 1 ;; esac
    head="$(git -C "$wt" rev-parse HEAD)"; want="$(paused_head_of "$n")"
    if [ "$head" != "$want" ]; then         # no recorded head counts as moved: kept
        suivi trial-kept "$n" head || true
        echo "tidy: HEAD moved since the pause (or no head recorded); kept" >&2
        return 1
    fi
    problems="$(sf_wt_problems "$wt")"
    if [ -n "$problems" ]; then
        if grep -qE 'uncommitted change|untracked file|ignored file' <<< "$problems"; then suivi trial-kept "$n" changed || true; fi
        printf 'tidy: kept:\n%s\n' "$problems" >&2
        return 1
    fi
    if ! sf_remove_wt "$wt"; then
        [ ! -d "$wt" ] || { echo "tidy: could not remove $wt; kept" >&2; return 1; }
        echo "tidy: $wt was removed by another tidy run meanwhile"   # the service and try.sh may both run it
    fi
    suivi trial-kept "$n" --clear || true
    echo "tidy: removed the trial folder $wt (branch kept)"
}

if [ -n "$tidy_n" ]; then
    tidy_trial "$tidy_n" || exit 1
    exit 0
fi

if [ -n "$done_parent" ]; then
    suivi is-package "$done_parent" || { echo "no package #$done_parent" >&2; exit 1; }
    left="$(package_worktrees "$done_parent" | paste -sd' ' -)"
    if [ -n "$left" ]; then
        echo "package #$done_parent still has worktrees: $left (merge and remove them first)" >&2
        exit 1
    fi
    suivi done "$done_parent"
    exit $?
fi

if [ "$dry" = 0 ] && [ -z "${SF_NO_FETCH:-}" ] && git -C "$main" remote | grep -qx origin; then
    git -C "$main" fetch origin
fi
base=main
git -C "$main" rev-parse --verify -q origin/main > /dev/null && base=origin/main

# End of a resume (#563), the folder exists and the issue is claimed: say when the branch head is not the recorded one,
# merge the base once (a conflict is aborted and named), list the entries to re-read, and only then clear `paused`
# (a killed resume merges again). $1 issue, $2 folder, $3 branch, $4 base.
resume_finish() {
    local n="$1" wt="$2" branch="$3" wbase="$4" files want cur ids
    want="$(paused_head_of "$n")"; cur="$(git -C "$wt" rev-parse HEAD)"
    if [ -n "$want" ] && [ "$want" != "$cur" ]; then
        rnotes+=("#$n: the branch head ($cur) is not the one recorded at the pause ($want); read git log before going on")
    fi
    if files="$(sf_merge_base_in "$wt" "$wbase")"; then
        rnotes+=("#$n: resumed $branch; $wbase merged into it once")
    else
        rnotes+=("#$n: resumed $branch; merging $wbase conflicts${files:+ in: $files}; the merge was aborted, the branch is untouched: merge $wbase yourself in $wt")
    fi
    ids="$(suivi test list --issue "$n" 2> /dev/null | awk -F'\t' '$4 == "(try)" && $2 != "ok" { printf "%s ", $1 }')"
    [ -z "$ids" ] || rnotes+=("#$n: re-read these trial entries against the new head before the user sees them: ${ids% }")
}

# Create (or find) the worktree of issue $1 titled $2 and claim the issue for this
# session. $3 = parent package, $4 = its colour (dry run only). Sets wt, colour, branch.
ensure_wt() {
    local n="$1" title="$2" parent="${3:-}" pcolour="${4:-}" args
    args=(--name "$(name_of "$title")")
    [ -z "$parent" ] || args+=(--parent "$parent")
    local ln wbase="$base" own
    ln="$(line_for "$n" "$parent")"   # refuses (exit 1) before anything is created
    if [ -n "$ln" ]; then
        wbase="origin/$ln"
        case " $used_lines " in *" $ln "*) ;; *) used_lines="${used_lines:+$used_lines }$ln" ;; esac
    fi
    if [ -z "$parent" ]; then         # a sub-issue's record carries no line: it inherits its parent's
        own="$(declared_line "$n")" || exit 1
        [ -z "$own" ] || args+=(--line "$own")
    fi
    wt="$root/feature$n"
    if [ -d "$wt" ]; then
        branch="$(git -C "$wt" symbolic-ref --short HEAD 2> /dev/null || echo '?')"
        if [ "$dry" = 0 ]; then
            colour="$(suivi claim "$n" "${args[@]}")" || exit 1
            # #563: a paused issue whose folder exists (a killed resume, or the folder try.sh recreated for a trial):
            # a resume. The marker goes, the base is merged once, `paused` is cleared last.
            local mk=""
            mk="$(sf_trial_marker "$wt" 2> /dev/null || true)"
            if suivi paused-info "$n" > /dev/null 2>&1 || { [ -n "$mk" ] && [ -f "$mk" ]; }; then
                [ -z "$mk" ] || rm -f "$mk"
                resume_finish "$n" "$wt" "$branch" "$wbase"
                resume_pending=1
            fi
            # #528: a rerun removes the leftover of an interrupted template copy (kept while a copy runs there)
            # and, only then, redoes the copy when the worktree has no target/.
            local tt stale
            tt="$(dirname "$0")/template-target.sh"
            stale="$("$tt" clear-stale "$wt" 2>&1 | tail -n 1 || true)"
            if [ -n "$stale" ]; then
                case "$stale" in
                *removed*) if [ -e "$wt/target" ]; then tnotes+=("#$n: $stale")
                    else tnotes+=("#$n: leftover of an interrupted copy removed; $("$tt" copy "$wt" 2>&1 | tail -n 1 | sed 's/^template: //' || true)"); fi ;;
                *) tnotes+=("#$n: $stale") ;;
                esac
            fi
            [ -z "${resume_pending:-}" ] || { suivi resumed "$n"; resume_pending=""; }
        else
            colour="${pcolour:-$(suivi claim --dry-run "$n" "${args[@]}" --avoid "$reserved")}" || exit 1
        fi
        return
    fi
    # #563: a branch of the issue exists (a paused package): resume from it, never from a recomputed slug.
    local found
    found="$(sf_issue_branches "$n")"
    if [ -n "$found" ]; then
        case "$found" in
        *$'\n'*) echo "chantier: #$n has several branches ($(printf '%s' "$found" | paste -sd' ' -)); keep one; nothing created" >&2; exit 1 ;;
        esac
        branch="$found"
        if sf_branch_merged "$n" "$branch" "$wbase"; then
            echo "chantier: #$n: $branch is already merged into $wbase; nothing created (release it, or open a new issue)" >&2
            exit 1
        fi
        [ "$(sf_branch_relation "$branch")" != diverged ] \
            || { echo "chantier: #$n: $branch and origin/$branch have diverged; nothing created (never forced): reconcile them by hand" >&2; exit 1; }
        if [ "$dry" = 1 ]; then
            if [ -n "$pcolour" ]; then
                colour="$pcolour"
            else
                colour="$(suivi claim --dry-run "$n" "${args[@]}" --avoid "$reserved")" || exit 1
                reserved="$reserved $colour"
            fi
            echo "would run: git worktree add $wt $branch (resume the existing branch); then would merge $wbase into it once, then copy the template target"
        else
            suivi claim --dry-run "$n" "${args[@]}" > /dev/null || exit 1   # refuse before creating anything
            mkdir -p "$root"
            sf_recreate_wt "$wt" "$branch" || exit 1
            colour="$(suivi claim "$n" "${args[@]}")" || exit 1
            resume_finish "$n" "$wt" "$branch" "$wbase"
            tnotes+=("#$n: $("$(dirname "$0")/template-target.sh" copy "$wt" 2>&1 | tail -n 1 || true)")
            suivi resumed "$n"      # LAST: a resume killed before this point merges again
        fi
        return
    fi
    branch="feature/$n-$(slug_of "$title")"
    if [ "$dry" = 1 ]; then
        if [ -n "$pcolour" ]; then
            colour="$pcolour"
        else
            colour="$(suivi claim --dry-run "$n" "${args[@]}" --avoid "$reserved")" || exit 1
            reserved="$reserved $colour"
        fi
        echo "would run: git worktree add $wt -b $branch --no-track $wbase; then would copy the template target (template-target.sh copy)"
    else
        suivi claim --dry-run "$n" "${args[@]}" > /dev/null || exit 1   # refuse before creating anything
        mkdir -p "$root"
        git -C "$main" worktree add "$wt" -b "$branch" --no-track "$wbase"
        colour="$(suivi claim "$n" "${args[@]}")" || exit 1
        # #523: a fresh worktree starts from the template target (one line, never an error).
        tnotes+=("#$n: $("$(dirname "$0")/template-target.sh" copy "$wt" 2>&1 | tail -n 1 || true)")
    fi
}
tnotes=()
rnotes=()   # #563: one line per resumed branch (merged once, or the conflict)

# Sub-issues of each given issue (one lookup per issue).
declare -A kids=()
for n in "${issues[@]}"; do kids[$n]="$(children_of "$n")"; done
for m in "${starts[@]:-}"; do
    [ -n "$m" ] || continue
    ok=0
    for n in "${issues[@]}"; do
        printf '%s\n' "${kids[$n]}" | cut -f1 | grep -qx "$m" && ok=1
    done
    [ "$ok" = 1 ] || { echo "--start $m: not a sub-issue of ${issues[*]}" >&2; exit 2; }
done

names=()
wts=()
brs=()
pkgnotes=()
for n in "${issues[@]}"; do
    title="$(title_of "$n")"
    if [ -z "${kids[$n]}" ]; then
        ensure_wt "$n" "$title"
        [ -n "$colour" ] || colour="?"
        names+=("$colour #$n $(name_of "$title")")
        wts+=("$wt")
        brs+=("$branch")
        continue
    fi
    # A package: one colour for all of it (the record of the parent).
    pname="$(name_of "$title")"
    pline="$(declared_line "$n")"
    pargs=(--package --name "$pname")
    [ -z "$pline" ] || pargs+=(--line "$pline")
    subargs=()
    while IFS=$'\t' read -r m mt; do
        [ -z "$m" ] || subargs+=(--sub "$m=$mt")
    done <<< "${kids[$n]}"
    if [ "$dry" = 1 ]; then
        pcolour="$(suivi claim --dry-run "$n" "${pargs[@]}" --avoid "$reserved")" || exit 1
        reserved="$reserved $pcolour"
    else
        pcolour="$(suivi claim "$n" "${pargs[@]}" "${subargs[@]}")" || exit 1
    fi
    note="Package $pcolour #$n $pname: sub-issues, in this order (second card of the start form, after the understanding card; the user removes or adds one):"
    k=0
    in_progress=0
    while IFS=$'\t' read -r m mt; do
        k=$((k + 1))
        started=0
        case " ${starts[*]:-} " in *" $m "*) started=1 ;; esac
        [ -d "$root/feature$m" ] && started=1
        mark=""
        if [ "$started" = 0 ]; then   # #563: a paused sub-issue keeps its branch; --start resumes it
            pb="$(sf_issue_branches "$m" | head -n 1)"
            pbase="$base"; [ -z "$pline" ] || pbase="origin/$pline"
            if [ -n "$pb" ] && ! sf_branch_merged "$m" "$pb" "$pbase" 2> /dev/null; then
                mark="  <- paused, --start resumes (branch $pb)"
            fi
        fi
        if [ "$started" = 1 ]; then
            ensure_wt "$m" "$mt" "$n" "$pcolour"
            names+=("$pcolour #$n › #$m $(name_of "$mt")")
            wts+=("$wt")
            brs+=("$branch")
            in_progress=1
            mark="  <- in progress, worktree $wt"
        fi
        note="$note"$'\n'"  $k. #$m $(name_of "$mt")$mark"
    done <<< "${kids[$n]}"
    if [ "$in_progress" = 0 ]; then
        names+=("$pcolour #$n $pname")
        wts+=("(none yet: package)")
        brs+=("-")
        note="$note"$'\n'"No worktree yet. After the start form, run: scripts/chantier.sh $n --start <sub-issue>  (e.g. --start $(printf '%s\n' "${kids[$n]}" | head -n 1 | cut -f1))"
    else
        note="$note"$'\n'"Start the next sub-issue with: scripts/chantier.sh $n --start <sub-issue>  (one worktree per sub-issue, created when it starts)"
    fi
    pkgnotes+=("$note")
done

if [ "$dry" = 1 ]; then echo "(dry run: nothing created)"; fi
echo "Work package briefing (scripts/chantier.sh); the tag goes in forms, the tracking page and notifications:"
for i in "${!names[@]}"; do
    echo "  ${names[$i]}  worktree ${wts[$i]}  branch ${brs[$i]}"
done
for x in "${rnotes[@]:-}"; do [ -z "$x" ] || echo "Resume $x"; done
for x in "${tnotes[@]:-}"; do [ -z "$x" ] || echo "Build cache $x"; done
[ -z "$used_lines" ] || echo "Line $used_lines: deliver with scripts/deliver.sh (merges into the line, never main); write Refs #<n>, not Closes: the issue stays open until the line lands."
for x in "${pkgnotes[@]:-}"; do [ -z "$x" ] || printf '%s\n' "$x"; done
tags=""
for x in "${names[@]}"; do tags="${tags:+$tags · }$x"; done
# The user tells parallel terminals apart by this tag, without reading (#418).
echo "Start EVERY message to the user with: $tags"
echo "Tracking page: $SF_TO_TEST_URL"
# Answers that arrived while no session owned the issue (#454): print and record them.
if [ "$dry" = 0 ]; then
    for n in "${issues[@]}"; do suivi news "$n" 2>/dev/null || true; done
fi
cat <<'BRIEFING'
Several issues: one worktree each, one session. Never work in another worktree.
Steps, in order:
 1. Read each issue, ALL its comments, the siblings, `git worktree list`
    (stokesforge-feature, section 1); `scripts/suivi.py status`; never edit .suivi.
 2. Agent `perimetre` first: scope; edge cases tagged stated / default / changes behaviour (last = card).
 3. One start form (stokesforge-bug-report/references/decision-form.md): `scripts/suivi.py qcm
    pose <n> data.js --title "..."`, read with `suivi.py qcm answers <id>` (one open form per issue; withdraw one with `qcm withdraw <id>`); Artifact only as
    fallback. First card: one-line understanding; a package: second card = sub-issue list and
    order. Lots no answer can change start at pose; name them in the report and in `set --what`.
 4. Each change of state: `scripts/suivi.py set <n> --state questions|code|essai|fusion
    --what "..." [--wait you|dep|ag --waiting "..."]` (a note is erased by the next `set`; `--wait you` needs a card: test add or qcm pose).
 5. Sonnet implements in the worktree (CLAUDE.md, "Delegation"). Visible change: a pre-trial
    agent walks the checks in the real app, fixes, re-verifies, then `suivi.py test add`
    (stokesforge-verification/references/suivi.md); then `scripts/try.sh <n>` opens the branch.
 6. All trial entries OK: announce it. Go-ahead = the page's merge button or the user's word;
    then, from the main checkout, `scripts/deliver.sh <n> <message-file>`. No CI polling: report,
    close, release (`suivi.py serve` shows red on the page); read the CI only for a tag, a
    release or a change to CI itself. The next sub-issue does not wait.
 7. Follow-ups: suivi.py test add; wrong commit: test merged --replace <old>.
    Nothing to launch: the PostToolUse hook arms `suivi.py wait` after a suivi.py call on your issue.
 8. Clean up: `chantier.sh --release <n>` (copy its line in the report); a package
    stopping with no worktree: `--pause <parent>`; after its last sub-issue: `--done`.
 9. Last line of the final report: nothing left, offer `/clear` (the user types it);
    something left, say what (stokesforge-verification, step 9).
BRIEFING
