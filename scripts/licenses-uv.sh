#!/usr/bin/env bash
# Delivers the notices of the `uv` binary into an assembled package (#641), when
# the package carries one (<pkg>/uv or <pkg>/uv.exe); does nothing otherwise.
# Refuses notices recorded for another uv version or another triple than the
# lock (vendor/uv/lock.env): regenerate them with scripts/uv-licenses.sh.
# Also writes licenses/uv/SOURCES.txt: where the source of uv and of its MPL-2.0
# crates is (MPL-2.0 asks it of whoever distributes the binary).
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

# MPL-2.0 (section 3.2): whoever receives the binary must be told where the source
# of the MPL files is. Four crates of uv's binary are MPL-2.0; their versions are
# read from the committed notices, so a notices set without them is refused.
{
    echo "Source of the uv binary shipped with StokesForge ($UV_VERSION, $TRIPLE)"
    echo
    echo "uv (MIT OR Apache-2.0), complete corresponding source of this exact version:"
    echo "  https://github.com/astral-sh/uv/archive/refs/tags/$UV_VERSION.tar.gz"
    echo "  sha256 $UV_SOURCE_SHA256"
    echo "  (the Cargo.lock of that tarball pins every crate below and the others)"
    echo
    echo "Crates linked into the binary under the Mozilla Public License 2.0. The source"
    echo "files of these crates are available, unmodified, from the upstream repository"
    echo "and from crates.io at the version shipped:"
    echo
    for entry in priority-queue:https://github.com/garro95/priority-queue \
        astral-pubgrub:https://github.com/astral-sh/pubgrub \
        astral-version-ranges:https://github.com/astral-sh/pubgrub \
        option-ext:https://github.com/soc/option-ext; do
        crate="${entry%%:*}"; upstream="${entry#*:}"
        version="$(sed -n "s/^  - $crate \\([0-9][^ ]*\\)\$/\\1/p" "$NOTICES_DIR/THIRD-PARTY-LICENSES.txt" | head -1)"
        [[ -n "$version" ]] || {
            echo "[licences] ERROR: MPL-2.0 crate $crate not found in $NOTICES_DIR/THIRD-PARTY-LICENSES.txt" >&2
            exit 1
        }
        echo "  $crate $version"
        echo "    upstream:  $upstream"
        echo "    crates.io: https://crates.io/crates/$crate/$version (download: https://static.crates.io/crates/$crate/$crate-$version.crate)"
    done
    echo
    echo "The full MPL-2.0 text is in THIRD-PARTY-LICENSES.txt, next to this file."
} > "$PACKAGE_DIR/licenses/uv/SOURCES.txt"
echo "[licences] OK: uv $UV_VERSION notices delivered in $PACKAGE_DIR/licenses/uv"
