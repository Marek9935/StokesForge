#!/usr/bin/env bash
# The Python interpreter of the TESTS (#639). SOURCE it (it exports variables),
# or run it with `--print` to see the interpreter path.
#
# Scripts and extensions run in a separate Python process (uv-managed in the
# application). Tests that exercise that process need an interpreter with the
# exact packages the application resolves by default. This script builds one
# with the vendored uv (scripts/uv-vendor.sh): `uv venv` + `uv pip install -r
# vendor/uv/test-requirements.txt`, all under
#   ${STOKESFORGE_TEST_PYTHON_DIR:-~/.cache/stokesforge/test-python}
# (never the home root). Idempotent: a stamp keyed on the uv lock and the
# requirements makes a second call instant, and a cache hit needs no network.
#
# Exports:
#   STOKESFORGE_SCRIPT_PYTHON, STOKESFORGE_EXTENSION_PYTHON  the interpreter
#   STOKESFORGE_UV                                           the vendored uv
#   STOKESFORGE_PYTHON_DIST        the base set of the packages (Python + wheels,
#                                  scripts/python-dist-vendor.sh): the offline
#                                  tests of #641 and the build of the default
#                                  environment use it
#   STOKESFORGE_REQUIRE_PYTHON=1   a missing interpreter fails the tests instead
#                                  of printing SKIPPED
# Needs nothing from the caller (REPO_ROOT is computed here).

_py_env_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
_py_env_run() (
    set -euo pipefail
    local root="$1"
    # shellcheck source=vendor/uv/lock.env
    source "$root/vendor/uv/lock.env"
    "$root/scripts/uv-vendor.sh" >&2
    "$root/scripts/python-dist-vendor.sh" >&2
    local uv="$root/vendor/uv/uv"
    [[ -x "$uv" ]] || uv="$root/vendor/uv/uv.exe"

    local base="${STOKESFORGE_TEST_PYTHON_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/stokesforge/test-python}"
    local key
    key="$(cat "$root/vendor/uv/lock.env" "$root/vendor/uv/test-requirements.txt" | sha256sum | cut -c1-16)"
    local env_dir="$base/env-$key"
    # A venv has the same layout everywhere but the folder: bin/python, Scripts/python.exe.
    local python="$env_dir/bin/python"
    [[ -d "$env_dir/Scripts" ]] && python="$env_dir/Scripts/python.exe"

    export UV_CACHE_DIR="${UV_CACHE_DIR:-$base/uv-cache}"
    export UV_PYTHON_INSTALL_DIR="${UV_PYTHON_INSTALL_DIR:-$base/python}"
    mkdir -p "$base"

    if [[ ! -f "$env_dir/.ready" ]]; then
        rm -rf "$env_dir"
        echo "[python-env] building the test interpreter in $env_dir" >&2
        "$uv" venv --python "$TEST_PYTHON_REQUEST" "$env_dir" >&2
        python="$env_dir/bin/python"
        [[ -d "$env_dir/Scripts" ]] && python="$env_dir/Scripts/python.exe"
        "$uv" pip install --python "$python" -r "$root/vendor/uv/test-requirements.txt" >&2
        "$python" -I -c "import numpy, scipy" >&2
        : > "$env_dir/.ready"
    fi
    printf '%s\n' "$python"
    printf '%s\n' "$uv"
    printf '%s\n' "$root/vendor/uv/python-dist"
)

_py_env_out="$(_py_env_run "$_py_env_root")" || {
    echo "[python-env] ERROR: could not prepare the test interpreter" >&2
    return 1 2> /dev/null || exit 1
}
STOKESFORGE_SCRIPT_PYTHON="$(sed -n 1p <<< "$_py_env_out")"
STOKESFORGE_UV="$(sed -n 2p <<< "$_py_env_out")"
STOKESFORGE_PYTHON_DIST="$(sed -n 3p <<< "$_py_env_out")"
# Git Bash on Windows: the tests are native programs, they need C:/... paths.
if command -v cygpath > /dev/null 2>&1; then
    STOKESFORGE_SCRIPT_PYTHON="$(cygpath -m "$STOKESFORGE_SCRIPT_PYTHON")"
    STOKESFORGE_UV="$(cygpath -m "$STOKESFORGE_UV")"
    STOKESFORGE_PYTHON_DIST="$(cygpath -m "$STOKESFORGE_PYTHON_DIST")"
fi
export STOKESFORGE_SCRIPT_PYTHON STOKESFORGE_UV STOKESFORGE_PYTHON_DIST
export STOKESFORGE_EXTENSION_PYTHON="$STOKESFORGE_SCRIPT_PYTHON"
export STOKESFORGE_REQUIRE_PYTHON=1
unset _py_env_root _py_env_out
if [[ "${BASH_SOURCE[0]}" == "$0" && "${1:-}" == "--print" ]]; then
    echo "$STOKESFORGE_SCRIPT_PYTHON"
fi
