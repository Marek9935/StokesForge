#!/usr/bin/env bash
# The script tests of the CI job `fmt`, in ONE list (#692). The job runs this file as a single step and
# scripts/test-all.sh runs it on a full run on Linux, so a change to a script cannot go red in CI after
# a green local test run: #659 changed test-all.sh, nothing local ran tools-test.sh, and main went red.
# Every test runs even after a red one; the red ones are listed at the end and the exit code is 1 if any
# failed. Takes about 20 s. Not in the list: scripts/versions-aligned.sh (needs the full history and the
# tags, so it stays its own CI step) and scripts/french-guard.py (test-all.sh runs it itself).
#
#   scripts/script-tests.sh
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

TESTS=(
    "python3 scripts/gitlab-status-test.py"
    "python3 scripts/french-guard-test.py"
    "scripts/release-notes-test.sh"
    "scripts/install-linux-test.sh"
    "scripts/glibc-floor-test.sh"
    "scripts/linux-packages-test.sh"
    "scripts/logo-dist-test.sh"
    "scripts/release-tag-test.sh"
    "scripts/tools-test.sh"
    "bash scripts/wait-for-test.sh"
    "python3 scripts/driver-test.py"
    "python3 scripts/libreoffice-module-test.py"
    "python3 scripts/time-report-test.py"
    "python3 scripts/hooks/bash-guard-test.py"
    "python3 scripts/hooks/read-only-guard-test.py"
)

red=()
for t in "${TESTS[@]}"; do
    echo "== $t"
    # shellcheck disable=SC2086  # the entries are plain words
    $t || red+=("$t")
done
if [ "${#red[@]}" -gt 0 ]; then
    echo "script-tests: ${#red[@]} red:" >&2
    printf '  %s\n' "${red[@]}" >&2
    exit 1
fi
echo "script-tests: all passed"
