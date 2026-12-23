#!/usr/bin/env bash
# Delivers the license texts into an already assembled package (#129).
# The Cargo resolution includes transitive dependencies and all platforms; it
# builds nothing. The notices of uv and of the base set (Python, numpy, scipy)
# are delivered only into a package that carries them (#641).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -eq 1 && -d "$1" ]] || {
    echo "Usage: scripts/licenses-dist.sh <assembled package directory>" >&2
    exit 1
}
PACKAGE_DIR="$(cd "$1" && pwd)"
# shellcheck source=licenses-tools.env
source "$REPO_ROOT/scripts/licenses-tools.env"

# uv notices (#641): delivered only when the package carries uv.
"$REPO_ROOT/scripts/licenses-uv.sh" "$PACKAGE_DIR"
# Base set (#641): delivered only when the package carries python-dist/.
"$REPO_ROOT/scripts/licenses-python-dist.sh" "$PACKAGE_DIR"
for tool in cargo-deny cargo-about; do
    command -v "$tool" >/dev/null || {
        echo "[licences] ERROR: install $tool (see docs/license-and-extensions.md)" >&2
        exit 1
    }
done
[[ "$(cargo-deny --version)" == "cargo-deny ${CARGO_DENY_VERSION}" &&
   "$(cargo-about --version)" == "cargo-about ${CARGO_ABOUT_VERSION}" ]] || {
    echo "[licences] ERROR: use the versions from scripts/licenses-tools.env" >&2
    exit 1
}

cd "$REPO_ROOT"
cargo deny --locked check licenses
TEMP_DIR="$(mktemp -d "$PACKAGE_DIR/.licenses-XXXXXX")"
trap 'rm -rf "$TEMP_DIR"' EXIT
"$REPO_ROOT/scripts/licenses-rust.sh" "$TEMP_DIR/THIRD-PARTY-LICENSES.txt"

cp LICENSE "$PACKAGE_DIR/"
mkdir -p "$PACKAGE_DIR/licenses/fonts" "$PACKAGE_DIR/licenses/epaint-default-fonts" \
    "$PACKAGE_DIR/licenses/phosphor" \
    "$PACKAGE_DIR/licenses/winit" "$PACKAGE_DIR/licenses/smithay-clipboard" \
    "$PACKAGE_DIR/licenses/liborigin"
for notice in vendor/fonts/*/OFL.txt; do
    family="$(basename "$(dirname "$notice")")"
    mkdir -p "$PACKAGE_DIR/licenses/fonts/$family"
    cp "$notice" "$PACKAGE_DIR/licenses/fonts/$family/OFL.txt"
done
cp crates/stokesforge-widgets/assets/icons/LICENSE "$PACKAGE_DIR/licenses/phosphor/LICENSE"
cp -a vendor/epaint-default-fonts/. "$PACKAGE_DIR/licenses/epaint-default-fonts/"
cp vendor/winit/LICENSE vendor/winit/STOKESFORGE.md "$PACKAGE_DIR/licenses/winit/"
cp vendor/smithay-clipboard/LICENSE "$PACKAGE_DIR/licenses/smithay-clipboard/"
cp vendor/liborigin/NOTICE "$PACKAGE_DIR/licenses/liborigin/"
mv "$TEMP_DIR/THIRD-PARTY-LICENSES.txt" "$PACKAGE_DIR/THIRD-PARTY-LICENSES.txt"
echo "[licences] OK: licenses and notices delivered in $PACKAGE_DIR"
