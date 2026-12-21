#!/usr/bin/env bash
# Sourced at the top of the heavy scripts listed under `[buildq] heavy` in .aidevdesk.toml, right
# after `set -euo pipefail`: when AIDevDesk is installed, the script runs again as one job of its
# shared build queue (`aidevdesk run --heavy -- <script> <args>`; a run the user types in a terminal
# starts at once). It runs as it is without AIDevDesk (CI, a contributor's machine), inside a job that
# is already queued (AIDEVDESK_BUILDQ_HELD), with AIDEVDESK_BUILDQ=off, or when the script is itself
# sourced by another one (its tests).
#
#   # shellcheck source=buildq.sh
#   . "$(dirname "${BASH_SOURCE[0]}")/buildq.sh"
if [ "${BASH_SOURCE[1]:-}" = "$0" ] && [ -z "${AIDEVDESK_BUILDQ_HELD:-}" ] && [ "${AIDEVDESK_BUILDQ:-}" != off ] \
    && command -v aidevdesk > /dev/null 2>&1; then
    exec aidevdesk run --heavy -- "$0" "$@"
fi
