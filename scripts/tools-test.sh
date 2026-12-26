#!/usr/bin/env bash
# Tests of the contributor tools that build nothing: scripts/try.sh (dry runs), scripts/test-all.sh
# (with a fake cargo), the run folders of the run-stokesforge driver, and scripts/python3-fallback.sh.
# Everything runs in throwaway repositories; nothing touches the real checkout. Run by the CI job `fmt`.
#
#   scripts/tools-test.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"
trap '[ -n "${KEEP:-}" ] || rm -rf "$tmp"' EXIT
# A check that follows a test-all.sh run prints that run first (command, exit code, tail of its output),
# so a red CI log or its GitLab comment says why (#692); the FAIL line stays the last one.
ta_ran=0 ta_rc=0
fail() {
    if [ "$ta_ran" = 1 ]; then
        echo "--- test-all.sh: last 30 lines of its output" >&2
        tail -n 30 "$tmp/ta.out" >&2
        echo "--- end of test-all.sh output, exit code $ta_rc" >&2
    fi
    echo "FAIL: $*" >&2
    exit 1
}
eq() { [ "$1" = "$2" ] || fail "$3: expected [$2], got [$1]"; }
unset AIDEVDESK_TARGET
# PATH without any real `aidevdesk` (test-all.sh trims through it when it is installed); the cases that want
# it put a fake one first.
clean_path="$(IFS=:; for d in $PATH; do [ -x "$d/aidevdesk" ] || printf '%s:' "$d"; done)"
clean_path="${clean_path%:}"

# ---- try.sh: a checkout with a commit on a branch, tried by --dir.
co="$tmp/co"
git init -q -b main "$co"; git -C "$co" config user.name t; git -C "$co" config user.email t@t
: > "$co/Cargo.toml"; git -C "$co" add Cargo.toml; git -C "$co" commit -q -m init
git -C "$co" checkout -q -b item/7-x; echo 1 > "$co/f"; git -C "$co" add f; git -C "$co" commit -q -m "change of item 7"
try() { "$here/try.sh" "$@"; }

out="$(try --dir "$co" --dry-run)" || fail "try --dir: $out"
echo "$out" | grep -q "CARGO_TARGET_DIR=$co/target" || fail "try target: $out"
echo "$out" | grep -q -- "would build: cargo build -p stokesforge-app --manifest-path $co/Cargo.toml" || fail "try build: $out"
echo "$out" | grep -q "would run: $co/target/debug/stokesforge-app" || fail "try run: $out"
echo "$out" | grep -q "== $co: item/7-x at" || fail "try names the folder and branch: $out"
echo "$out" | grep -qE '^[0-9a-f]{7,} change of item 7$' || fail "try lists the commits not on main: $out"
grep -q 'STOKESFORGE_DEMO=1' "$here/try.sh" || fail "try.sh opens the demo"
[ ! -e "$co/target" ] || fail "a dry run created the target"
# The target branch comes from AIDEVDESK_TARGET (an integration line), else main.
git -C "$co" branch -q line item/7-x
out="$(AIDEVDESK_TARGET=line try --dir "$co" --dry-run)"
echo "$out" | grep -qE '^[0-9a-f]{7,} change of item 7$' && fail "try against its line lists the line's commits: $out"
# --dir=<folder>, and options in any order.
out="$(try --dry-run --dir="$co")" || fail "try --dir=: $out"
echo "$out" | grep -q "CARGO_TARGET_DIR=$co/target" || fail "try --dir= target: $out"
# --release (#474), before or after the folder: release build and binary; absent, neither.
echo "$out" | grep -q -- '--release' && fail "try dry-run mentions release"
for rel in "--dry-run --release --dir $co" "--dir $co --dry-run --release" "--release --dir $co --dry-run"; do
    # shellcheck disable=SC2086
    rout="$(try $rel)"
    echo "$rout" | grep -q 'would build: cargo build --release -p stokesforge-app' || fail "try $rel build: $rout"
    echo "$rout" | grep -q "would run: $co/target/release/stokesforge-app" || fail "try $rel run: $rout"
done
# #518: a .stf argument is opened as a copy; a missing file or another extension is refused.
: > "$tmp/proj.stf"; : > "$tmp/data.csv"
out="$(try --dir "$co" --dry-run "$tmp/proj.stf")" || fail "try.sh with a .stf failed"
echo "$out" | grep -q 'would run:.*stokesforge-app .*stokesforge-try\..*/proj.stf' || fail "try.sh does not run the copy: $out"
if try --dir "$co" --dry-run "$tmp/none.stf" > /dev/null 2>&1; then fail "try.sh accepted a missing file"; fi
if try --dir "$co" --dry-run "$tmp/data.csv" > /dev/null 2>&1; then fail "try.sh accepted a .csv"; fi
# --python (#549) has no effect since #639: accepted, same build, a note.
pout="$(try --dir "$co" --dry-run --python 2> "$tmp/err")" || fail "try --python failed"
echo "$pout" | grep -q -- '--features' && fail "try --python still passes features: $pout"
grep -q 'no effect' "$tmp/err" || fail "try --python note: $(cat "$tmp/err")"
# Refusals: a missing folder, a folder that is no checkout, an unknown option, --dir without a folder.
if try --dir "$tmp/none" --dry-run 2> /dev/null; then fail "try accepted a missing folder"; fi
mkdir -p "$tmp/empty"
if try --dir "$tmp/empty" --dry-run 2> /dev/null; then fail "try accepted a folder without Cargo.toml"; fi
echo "$out" | grep -qx 'STOKESFORGE_SAVE_PROMPT=0' || fail "try dry-run default save prompt: $out"
aout="$(try --dir "$co" --dry-run --ask-save)" || fail "try --ask-save: $aout"
echo "$aout" | grep -qx 'STOKESFORGE_SAVE_PROMPT=1' || fail "try --ask-save prints 1: $aout"
echo "$aout" | grep -q -- "would build: cargo build -p stokesforge-app --manifest-path $co/Cargo.toml" || fail "try --ask-save build: $aout"
echo "$aout" | grep -q "would run: $co/target/debug/stokesforge-app" || fail "try --ask-save run: $aout"
hout="$(try --help)"
echo "$hout" | grep -q -- '--ask-save' || fail "try --help does not mention --ask-save"
echo "$hout" | grep -q 'a trial never waits behind agent builds' || fail "try --help is cut before the end of the header"
if try --dir "$co" --dry-run --bogus 2> /dev/null; then fail "try accepted an unknown option"; fi
if try --dry-run --dir 2> /dev/null; then fail "try accepted --dir without a folder"; fi
# Without --dir: the checkout holding the script.
out="$(try --dry-run)" || fail "try without --dir: $out"
echo "$out" | grep -q "CARGO_TARGET_DIR=$(cd "$here/.." && pwd)/target" || fail "try without --dir target: $out"

# ---- Driver: two checkouts get two run folders.
for r in r1 r2; do
    mkdir -p "$tmp/$r/.claude/skills/run-stokesforge"
    cp "$here/../.claude/skills/run-stokesforge/driver.py" "$tmp/$r/.claude/skills/run-stokesforge/"
done
w1="$(env -u SF_RUN_DIR -u SF_DISPLAY python3 "$tmp/r1/.claude/skills/run-stokesforge/driver.py" where)"
w2="$(env -u SF_RUN_DIR -u SF_DISPLAY python3 "$tmp/r2/.claude/skills/run-stokesforge/driver.py" where)"
[ "$w1" != "$w2" ] || fail "driver run folders are equal: $w1"

# ---- test-all.sh: nextest when present (then the doc tests), plain cargo test otherwise,
# a red step fails the script, arguments are refused. A fake cargo logs its calls.
fc="$tmp/fakecargo"; mkdir -p "$fc"
cat > "$fc/cargo" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_LOG"
case "$1 $2" in
    "nextest --version") [ "${FAKE_NEXTEST:-1}" = 1 ] || exit 1 ;;
    "nextest run") [[ " $* " == *" --no-run "* ]] && echo "${AIDEVDESK_BUILDQ_CLASS:-none}" >> "$FAKE_LOG.class"; [ "${FAKE_RED:-}" != nextest ] || exit 1 ;;
    "fmt --all") [ "${FAKE_RED:-}" != fmt ] || exit 1 ;;
    "test --workspace") [ "${FAKE_RED:-}" != doc ] || { [[ " $* " == *" --doc "* ]] && exit 1; } ;;
esac
exit 0
EOF
chmod +x "$fc/cargo"
# A fake aidevdesk (for the trim) logs its calls; without it on PATH there is no trim.
fa="$tmp/fakeaidevdesk"; mkdir -p "$fa"
# shellcheck disable=SC2016
printf '#!/usr/bin/env bash\necho "$*" >> "$TRIM_LOG"\n[ -z "${TRIM_FAIL:-}" ] || exit 1\n' > "$fa/aidevdesk"; chmod +x "$fa/aidevdesk"
# A copy of test-all.sh inside a sandbox git repository.
tas="$tmp/tasb"; mkdir -p "$tas/scripts"
cp "$here/test-all.sh" "$here/python3-fallback.sh" "$tas/scripts/"
printf 'import os, sys\nsys.exit(1 if os.environ.get("FAKE_RED") == "french" else 0)\n' > "$tas/scripts/french-guard.py"
# test-all.sh sources the test-interpreter script (#639): a stub, no uv here.
printf '#!/usr/bin/env bash\nexport STOKESFORGE_REQUIRE_PYTHON=1\n' > "$tas/scripts/python-env.sh"
# #659: a full run on Linux calls scripts/windows-check.sh; the stub logs the call, red on FAKE_RED=windows.
cat > "$tas/scripts/windows-check.sh" <<'EOF2'
#!/usr/bin/env bash
echo windows-check >> "$FAKE_LOG"
[ "${FAKE_RED:-}" != windows ] || exit 1
EOF2
chmod +x "$tas/scripts/windows-check.sh"
git init -q -b main "$tas"; git -C "$tas" config user.name t; git -C "$tas" config user.email t@t
git -C "$tas" add scripts; git -C "$tas" commit -q -m init
: > "$tmp/trim.log"
ta() {
    : > "$tmp/fake.log"; rm -f "$tmp/fake.log.class"; ta_ran=1
    PATH="$fc:${FAKE_PATH:+$FAKE_PATH:}$clean_path" FAKE_LOG="$tmp/fake.log" TRIM_LOG="$tmp/trim.log" "$tas/scripts/test-all.sh" "$@" > "$tmp/ta.out" 2>&1 && ta_rc=0 || ta_rc=$?
    return "$ta_rc"
}
# windows-check is part of a full run on Linux only.
wc=""; [ "$(uname -s)" != Linux ] || wc="windows-check
"
ta || fail "test-all: nextest present, exit code"
eq "$(grep -v -- '--version' "$tmp/fake.log")" "fmt --all -- --check
${wc}nextest run --workspace --no-fail-fast
test --workspace --doc" "test-all: fmt check, then nextest, then doc tests, in order"
FAKE_NEXTEST=0 ta || fail "test-all: nextest absent, exit code"
eq "$(grep -v -- '--version' "$tmp/fake.log")" "fmt --all -- --check
${wc}test --workspace" "test-all: nextest absent runs the fmt check and cargo test --workspace only"
set +e; FAKE_RED=nextest ta; rc=$?; set -e
[ "$rc" -ne 0 ] || fail "test-all: red nextest must fail"
set +e; FAKE_RED=doc ta; rc=$?; set -e
[ "$rc" -ne 0 ] || fail "test-all: red doc tests must fail"
set +e; FAKE_RED=fmt ta; rc=$?; set -e
[ "$rc" -ne 0 ] || fail "test-all: a fmt failure must fail"
if [ -n "$wc" ]; then
    set +e; FAKE_RED=windows ta; rc=$?; set -e
    [ "$rc" -ne 0 ] || fail "test-all: a red Windows check must fail"
    grep -qE 'nextest run|test --workspace' "$tmp/fake.log" && fail "test-all: a red Windows check still ran tests: $(cat "$tmp/fake.log")"
fi
set +e; FAKE_RED=french ta; rc=$?; set -e
[ "$rc" -ne 0 ] || fail "test-all: a French-guard failure must fail"
set +e; ta some_filter; rc=$?; set -e
[ "$rc" -ne 0 ] || fail "test-all: an argument must be refused"
eq "$(grep -c . "$tmp/fake.log")" 0 "test-all: a refused argument runs no cargo"
# It writes no stamp of its own: AIDevDesk's `aidevdesk test` does.
[ ! -e "$tas/.git/sf-tested" ] && [ ! -e "$tas/.git/aidevdesk" ] || fail "test-all wrote a stamp"
# #589: license supplements that no longer match their files fail before any test.
mkdir -p "$tas/vendor/crate-license-notices"; echo v1 > "$tas/Cargo.lock"
(cd "$tas" && sha256sum Cargo.lock > vendor/crate-license-notices/checksums.sha256)
ta || fail "test-all: matching license supplements, exit code"
echo v2 > "$tas/Cargo.lock"
set +e; ta; rc=$?; set -e
[ "$rc" -ne 0 ] || fail "test-all: stale license supplements must fail"
grep -Fq 'sha256sum Cargo.lock vendor/crate-license-notices/NOTICE.txt vendor/crate-license-notices/provenance.json > vendor/crate-license-notices/checksums.sha256' "$tmp/ta.out" || fail "test-all: stale license supplements give no regeneration command (#735): $(cat "$tmp/ta.out")"
eq "$(grep -v -- '--version' "$tmp/fake.log")" "fmt --all -- --check" "test-all: stale license supplements run no test"
rm -r "$tas/vendor" "$tas/Cargo.lock"

# #648: after a green FULL run on a clean tree, with aidevdesk on PATH: a no-op listing in class small,
# then `aidevdesk cargo-template trim <checkout> <log> --incremental`; never without aidevdesk, after a red
# run, on a dirty tree or with SF_NO_TRIM=1; a failing trim keeps exit 0.
FAKE_PATH="$fa" ta || fail "test-all: trim run, exit code"
grep -q 'nextest run --workspace --no-run --cargo-message-format json' "$tmp/fake.log" || fail "test-all: no no-op listing: $(cat "$tmp/fake.log")"
eq "$(cat "$tmp/fake.log.class")" small "test-all: the listing runs in the class small"
eq "$(sed 's# /[^ ]*/tasb # tasb #; s# [^ ]* --incremental$# LOG --incremental#' "$tmp/trim.log")" "cargo-template trim tasb LOG --incremental" "test-all: trim call"
: > "$tmp/trim.log"
ta || fail "test-all: without aidevdesk"
eq "$(grep -c . "$tmp/trim.log")" 0 "test-all: trimmed without aidevdesk"
SF_NO_TRIM=1 FAKE_PATH="$fa" ta || fail "test-all: SF_NO_TRIM"
eq "$(grep -c . "$tmp/trim.log")" 0 "test-all: SF_NO_TRIM still trimmed"
set +e; FAKE_PATH="$fa" FAKE_RED=nextest ta; set -e
eq "$(grep -c . "$tmp/trim.log")" 0 "test-all: a red run trimmed"
touch "$tas/untracked"
FAKE_PATH="$fa" ta || fail "test-all: untracked file, exit code"
eq "$(grep -c . "$tmp/trim.log")" 0 "test-all: a dirty tree trimmed"
rm "$tas/untracked"
FAKE_PATH="$fa" TRIM_FAIL=1 ta || fail "test-all: a failing trim changed the exit code"

# #619: short run when only documentation changed since a commit AIDevDesk stamped as tested.
head_of() { git -C "$tas" rev-parse HEAD; }
sd="$tas/.git/aidevdesk/tested"
stamp() { mkdir -p "$sd"; echo "2026-12-21T00:00:00+0100 aidevdesk test 7" > "$sd/$(head_of)"; }
ta || fail "test-all: full run before the short-run cases"
stamp
mkdir -p "$tas/docs"; echo a > "$tas/docs/a.md"; echo c > "$tas/NOTES.md"
git -C "$tas" add docs NOTES.md; git -C "$tas" commit -q -m doc1
ta || fail "test-all: doc-only change, exit code"
grep -q 'nextest run' "$tmp/fake.log" && fail "test-all: a doc-only change ran the full tests"
grep -q 'windows-check' "$tmp/fake.log" && fail "test-all: a short run called windows-check"
grep -q 'test -p stokesforge-arch-guard' "$tmp/fake.log" || fail "test-all: the short run skipped arch-guard"
grep -q 'test -p stokesforge-app --test guards' "$tmp/fake.log" || fail "test-all: the short run skipped the app guards"
grep -q 'manual_labels' "$tmp/fake.log" && fail "test-all: manual tests ran without a manual/ change"
# The head's own stamp is never its baseline; an older one still is (a short run again).
stamp
ta || fail "test-all: stamped head"
grep -q 'test -p stokesforge-arch-guard' "$tmp/fake.log" || fail "test-all: a stamped head lost its older baseline"
mkdir -p "$tas/manual/src"; echo m > "$tas/manual/src/p.md"; git -C "$tas" add manual; git -C "$tas" commit -q -m doc2
ta || fail "test-all: second doc-only change"
grep -q 'test -p stokesforge-app --test manual_labels' "$tmp/fake.log" || fail "test-all: manual/ change did not run manual_labels"
grep -q 'nextest run' "$tmp/fake.log" && fail "test-all: second doc-only change ran the full tests"
# SF_FULL forces the full run.
SF_FULL=1 ta || fail "test-all: SF_FULL"
grep -q 'nextest run' "$tmp/fake.log" || fail "test-all: SF_FULL did not run the full tests"
# A script, a code file or an image makes it full.
for f in scripts/x.sh crates/y.rs manual/src/z.png docs/q.rs sub/README.txt; do
    mkdir -p "$tas/$(dirname "$f")"; echo 1 > "$tas/$f"; git -C "$tas" add "$f"; git -C "$tas" commit -q -m "non-doc $f"
    ta || fail "test-all: $f"
    grep -q 'nextest run' "$tmp/fake.log" || fail "test-all: $f counted as documentation"
    git -C "$tas" rm -q -f "$f"; git -C "$tas" commit -q -m "rm $f"
done
# No stamp at all (no AIDevDesk): full run even for a doc-only change.
rm -rf "$tas/.git/aidevdesk"; echo b >> "$tas/docs/a.md"; git -C "$tas" commit -q -am doc3
ta || fail "test-all: no baseline"
grep -q 'nextest run' "$tmp/fake.log" || fail "test-all: no baseline but a short run"

ta_ran=0

# ---- #692: scripts/script-tests.sh runs every test of its list after a red one, lists the red ones, exits 1.
# Sandbox copy whose list entries are stubs: every one logs its name, the sixth is red.
sb="$tmp/stsb"; mkdir -p "$sb/scripts"; cp "$here/script-tests.sh" "$sb/scripts/"
n=0
for name in $(grep -oE 'scripts/[a-z0-9/-]+-test\.(sh|py)' "$here/script-tests.sh"); do
    n=$((n + 1)); red=0; [ "$n" = 6 ] && red=1
    mkdir -p "$(dirname "$sb/$name")"   # scripts/hooks/ (#699)
    case "$name" in
        *.py) printf 'import sys\nopen(%s, "a").write(%s)\nsys.exit(%s)\n' "'$tmp/st.log'" "'$name\\n'" "$red" > "$sb/$name" ;;
        *) printf '#!/usr/bin/env bash\necho %s >> "%s"\nexit %s\n' "$name" "$tmp/st.log" "$red" > "$sb/$name"; chmod +x "$sb/$name" ;;
    esac
done
: > "$tmp/st.log"
set +e; "$sb/scripts/script-tests.sh" > "$tmp/st.out" 2>&1; rc=$?; set -e
eq "$rc" 1 "script-tests: a red test fails the run"
eq "$(grep -c . "$tmp/st.log")" "$n" "script-tests: every test ran, also after the red one"
grep -q '1 red' "$tmp/st.out" || fail "script-tests: red count not printed: $(cat "$tmp/st.out")"

# ---- #627: Git Bash on Windows has `python` but no `python3`; the fallback makes `python3` run
# `python`, also in a child script, and leaves a PATH without `python` alone.
py="$tmp/onlypython"; mkdir -p "$py"; ln -s "$(command -v python3)" "$py/python"
eq "$(PATH="$py" /bin/bash -c '. "$1"; python3 -c "print(6 * 7)"; /bin/bash -c "python3 -c \"print(1)\""' _ "$here/python3-fallback.sh")" "$(printf '42\n1')" "python3 fallback"
nopy="$tmp/nopython"; mkdir -p "$nopy"
eq "$(PATH="$nopy" /bin/bash -c '. "$1"; type -t python3 || echo none' _ "$here/python3-fallback.sh")" none "python3 fallback without python"
# Sourcing it changes nothing where `python3` exists.
eq "$(/bin/bash -c '. "$1"; type -t python3' _ "$here/python3-fallback.sh")" file "python3 fallback leaves a real python3"

echo "tools-test: all passed"
