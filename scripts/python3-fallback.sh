#!/usr/bin/env bash
# Git Bash on Windows has no `python3`, only `python` (#627): the scripts call `python3`,
# and one that silenced its errors skipped its checks without a word on a missing
# interpreter. Sourced, not run, by test-all.sh.
#
# When `python3` is missing and `python` is a Python 3, `python3` becomes a function that
# runs `python`, exported so the scripts these ones start inherit it. Elsewhere: no change.

if ! command -v python3 > /dev/null 2>&1 && command -v python > /dev/null 2>&1 \
    && python -c 'import sys; sys.exit(sys.version_info[0] != 3)' > /dev/null 2>&1; then
    python3() { python "$@"; }
    export -f python3
fi

# `python_path <path>`: the path as the Python above understands it. Under Git Bash the
# interpreter is a native Windows program: an MSYS path (/d/a/...) reaches it unchanged
# when the argument conversion is off (app-dist-windows.sh exports MSYS2_ARG_CONV_EXCL='*')
# and it fails with FileNotFoundError (#652). Elsewhere: the path as given.
python_path() {
    if command -v cygpath > /dev/null 2>&1; then cygpath -m "$1"; else printf '%s' "$1"; fi
}
