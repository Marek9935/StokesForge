#!/usr/bin/env bash
# Vendors the pinned `uv` binary into vendor/uv/ (#638, a trial: no packaging yet).
#
# Idempotent. Reads the version and the sha256 of each archive from
# vendor/uv/lock.env, refuses an archive whose sha256 differs, and leaves
# vendor/uv/uv (vendor/uv/uv.exe under Git Bash on Windows). Touches nothing
# outside vendor/uv/.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENDOR_DIR="$REPO_ROOT/vendor/uv"
# Git Bash on Windows has `python`, not `python3` (#627): the zip extraction below needs it.
# shellcheck source=scripts/python3-fallback.sh
. "$REPO_ROOT/scripts/python3-fallback.sh"
# shellcheck source=../vendor/uv/lock.env
source "$VENDOR_DIR/lock.env"

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
        TRIPLE="x86_64-pc-windows-msvc"; EXT="zip"; BIN="uv.exe"; WANT="$UV_SHA256_WINDOWS_X86_64" ;;
    Linux)
        [[ "$(uname -m)" == "x86_64" ]] || { echo "[uv] ERROR: only x86_64 is locked" >&2; exit 1; }
        TRIPLE="x86_64-unknown-linux-gnu"; EXT="tar.gz"; BIN="uv"; WANT="$UV_SHA256_LINUX_X86_64" ;;
    *) echo "[uv] ERROR: unsupported system $(uname -s)" >&2; exit 1 ;;
esac

ARCHIVE="$VENDOR_DIR/uv-$UV_VERSION-$TRIPLE.$EXT"
TARGET="$VENDOR_DIR/$BIN"

if [[ -x "$TARGET" ]] && "$TARGET" --version 2> /dev/null | grep -q "^uv $UV_VERSION\b"; then
    echo "[uv] already vendored: $TARGET ($UV_VERSION)"
    exit 0
fi

if [[ ! -f "$ARCHIVE" ]]; then
    URL="https://github.com/astral-sh/uv/releases/download/$UV_VERSION/uv-$TRIPLE.$EXT"
    echo "[uv] downloading $URL"
    mkdir -p "$VENDOR_DIR"
    # A bare file name from inside the folder: on Windows a native curl does not
    # understand the MSYS path (/d/a/...) of an absolute -o and fails with
    # "No such file or directory" (dist-windows, #641).
    (cd "$VENDOR_DIR" && curl -fL --retry 3 -o "$(basename "$ARCHIVE").part" "$URL")
    mv "$ARCHIVE.part" "$ARCHIVE"
fi

GOT="$(sha256sum "$ARCHIVE" | cut -d' ' -f1)"
if [[ "$GOT" != "$WANT" ]]; then
    rm -f "$ARCHIVE"
    echo "[uv] ERROR: sha256 $GOT, lock $WANT (archive removed)" >&2
    exit 1
fi

WORK="$(mktemp -d "$VENDOR_DIR/.extract.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
if [[ "$EXT" == "zip" ]]; then
    python3 -I -m zipfile -e "$(python_path "$ARCHIVE")" "$(python_path "$WORK")"
    SRC="$WORK/$BIN"
else
    tar -xzf "$ARCHIVE" -C "$WORK"
    SRC="$WORK/uv-$TRIPLE/$BIN"
fi
[[ -f "$SRC" ]] || { echo "[uv] ERROR: $BIN not found in the archive" >&2; exit 1; }
install -m 755 "$SRC" "$TARGET"
"$TARGET" --version | grep -q "^uv $UV_VERSION\b" || { echo "[uv] ERROR: wrong version after extraction" >&2; exit 1; }
echo "[uv] vendored $TARGET ($UV_VERSION)"
