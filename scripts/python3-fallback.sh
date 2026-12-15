#!/usr/bin/env bash
# Git Bash on Windows has no `python3`, only `python` (#627): the delivery scripts call
# `python3`, and some of them (deliver.sh) silence its errors, so a missing interpreter
# skipped their checks without a word. Sourced, not run: test-all.sh and workflow-lib.sh
# (hence chantier.sh, try.sh, deliver.sh, line.sh, main-lock.sh, template-target.sh).
#
# When `python3` is missing and `python` is a Python 3, `python3` becomes a function that
# runs `python`, exported so the scripts these ones start inherit it. Elsewhere: no change.

if ! command -v python3 > /dev/null 2>&1 && command -v python > /dev/null 2>&1 \
    && python -c 'import sys; sys.exit(sys.version_info[0] != 3)' > /dev/null 2>&1; then
    python3() { python "$@"; }
    export -f python3
fi
