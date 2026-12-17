#!/usr/bin/env bash
# Delivers the notices of the `uv` binary into an assembled package (#641), when
# the package carries one (<pkg>/uv or <pkg>/uv.exe); does nothing otherwise.
# Refuses notices recorded for another uv version or another triple than the
# lock (vendor/uv/lock.env): regenerate them with scripts/uv-licenses.sh.
# Called by scripts/licenses-dist.sh; tested by scripts/licenses-test.sh.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -eq 1 && -d "$1" ]] || {
    echo "Usage: scripts/licenses-uv.sh <assembled package directory>" >&2
    exit 1
}
PACKAGE_DIR="$(cd "$1" && pwd)"
if [[ -f "$PACKAGE_DIR/uv.exe" ]]; then
    PLATFORM=windows; TRIPLE=x86_64-pc-windows-msvc
elif [[ -f "$PACKAGE_DIR/uv" ]]; then
    PLATFORM=linux; TRIPLE=x86_64-unknown-linux-gnu
else
    exit 0
fi
# shellcheck source=../vendor/uv/lock.env
source "$REPO_ROOT/vendor/uv/lock.env"
NOTICES_DIR="$REPO_ROOT/vendor/uv/licenses-$PLATFORM"
[[ -f "$NOTICES_DIR/versions.env" ]] || {
    echo "[licences] ERROR: vendor/uv/licenses-$PLATFORM is missing (scripts/uv-licenses.sh)" >&2
    exit 1
}
# shellcheck source=../vendor/uv/licenses-linux/versions.env
source "$NOTICES_DIR/versions.env"
if [[ "$UV_VERSION" != "$LICENSE_UV_VERSION" || "$UV_SOURCE_SHA256" != "$LICENSE_UV_SOURCE_SHA256" ||
      "$TRIPLE" != "$LICENSE_UV_TRIPLE" ]]; then
    echo "[licences] ERROR: update vendor/uv/licenses-$PLATFORM to match the uv lock (scripts/uv-licenses.sh)" >&2
    exit 1
fi
for notice in THIRD-PARTY-LICENSES.txt LICENSE-MIT LICENSE-APACHE; do
    [[ -s "$NOTICES_DIR/$notice" ]] || {
        echo "[licences] ERROR: uv notice missing: $NOTICES_DIR/$notice" >&2
        exit 1
    }
done
mkdir -p "$PACKAGE_DIR/licenses/uv"
cp "$NOTICES_DIR/THIRD-PARTY-LICENSES.txt" "$NOTICES_DIR/LICENSE-MIT" "$NOTICES_DIR/LICENSE-APACHE" \
    "$PACKAGE_DIR/licenses/uv/"
echo "[licences] OK: uv $UV_VERSION notices delivered in $PACKAGE_DIR/licenses/uv"
