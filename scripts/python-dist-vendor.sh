#!/usr/bin/env bash
# Fetches the BASE SET of the packages (#641): the default Python and the numpy
# and scipy wheels, into vendor/uv/python-dist/ (ignored by git), the very
# layout a package carries next to stokesforge-app:
#
#   python-dist/python-version                      exact Python version
#   python-dist/python/<release>/cpython-...tar.gz  read through a file:// mirror
#   python-dist/wheels/numpy-....whl, scipy-....whl the only package source offline
#
# Usage: scripts/python-dist-vendor.sh [linux|windows] [<target folder>]
# Platform defaults to this system, the target to vendor/uv/python-dist.
# Idempotent; every file is checked against the sha256 of vendor/uv/lock.env
# and the wheel versions against vendor/uv/test-requirements.txt (users and
# tests run the same numpy and scipy). Downloads only into the target folder.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../vendor/uv/lock.env
source "$REPO_ROOT/vendor/uv/lock.env"

PLATFORM="${1:-}"
if [[ -z "$PLATFORM" ]]; then
    case "$(uname -s)" in
        MINGW*|MSYS*|CYGWIN*) PLATFORM=windows ;;
        Linux) PLATFORM=linux ;;
        *) echo "[python-dist] ERROR: unsupported system $(uname -s)" >&2; exit 1 ;;
    esac
fi
case "$PLATFORM" in
    linux)
        TRIPLE=x86_64-unknown-linux-gnu; SUFFIX=LINUX_X86_64 ;;
    windows)
        TRIPLE=x86_64-pc-windows-msvc; SUFFIX=WINDOWS_X86_64 ;;
    *) echo "Usage: scripts/python-dist-vendor.sh [linux|windows] [<target folder>]" >&2; exit 1 ;;
esac
TARGET="${2:-$REPO_ROOT/vendor/uv/python-dist}"

ref() { local name="$1"; printf '%s' "${!name}"; }
PBS_FILE="cpython-${PYTHON_VERSION}+${PBS_RELEASE}-${TRIPLE}-install_only_stripped.tar.gz"
PBS_URL="https://github.com/astral-sh/python-build-standalone/releases/download/${PBS_RELEASE}/cpython-${PYTHON_VERSION}%2B${PBS_RELEASE}-${TRIPLE}-install_only_stripped.tar.gz"
PBS_WANT="$(ref "PBS_SHA256_$SUFFIX")"

fetch() { # <url> <file> <sha256>
    local url="$1" file="$2" want="$3" got
    if [[ -f "$file" ]] && [[ "$(sha256sum "$file" | cut -d' ' -f1)" == "$want" ]]; then
        return 0
    fi
    mkdir -p "$(dirname "$file")"
    echo "[python-dist] downloading $url"
    # Bare file name from inside the folder (a native Windows curl does not
    # understand an absolute MSYS path, #641).
    (cd "$(dirname "$file")" && curl -fL --retry 3 -o "$(basename "$file").part" "$url")
    got="$(sha256sum "$file.part" | cut -d' ' -f1)"
    if [[ "$got" != "$want" ]]; then
        rm -f "$file.part"
        echo "[python-dist] ERROR: sha256 $got for $url, lock $want" >&2
        exit 1
    fi
    mv "$file.part" "$file"
}

# The wheels are the pins of the test interpreter: same versions or no delivery.
for package in numpy scipy; do
    pinned="$(sed -n "s/^${package}==\(.*\)$/\1/p" "$REPO_ROOT/vendor/uv/test-requirements.txt")"
    upper="$(printf '%s' "$package" | tr '[:lower:]' '[:upper:]')"
    wheel="$(ref "WHEEL_${upper}_$SUFFIX")"
    [[ "$wheel" == "${package}-${pinned}-"* ]] || {
        echo "[python-dist] ERROR: $wheel does not match ${package}==${pinned} of vendor/uv/test-requirements.txt" >&2
        exit 1
    }
done

fetch "$PBS_URL" "$TARGET/python/$PBS_RELEASE/$PBS_FILE" "$PBS_WANT"
for package in NUMPY SCIPY; do
    fetch "$(ref "WHEEL_${package}_${SUFFIX}_URL")" "$TARGET/wheels/$(ref "WHEEL_${package}_$SUFFIX")" \
        "$(ref "WHEEL_${package}_${SUFFIX}_SHA256")"
done
printf '%s\n' "$PYTHON_VERSION" > "$TARGET/python-version"
echo "[python-dist] OK: $PLATFORM base set (Python $PYTHON_VERSION, numpy, scipy) in $TARGET"
