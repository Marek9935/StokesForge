#!/usr/bin/env bash
# Regenerates the license notices of the pinned `uv` binary (#641).
#
# Run once per uv pin change (vendor/uv/lock.env), commit the result:
#   scripts/uv-licenses.sh
# Downloads the GitHub source tarball of the pinned tag into
# ~/.cache/stokesforge/uv-src (checks UV_SOURCE_SHA256), runs the pinned
# cargo-about (scripts/licenses-tools.env) on uv's own workspace for the `uv`
# binary and each target triple, and writes vendor/uv/licenses-{linux,windows}/:
# THIRD-PARTY-LICENSES.txt, LICENSE-MIT, LICENSE-APACHE, versions.env.
# scripts/licenses-dist.sh refuses notices whose recorded version differs from
# the lock. Needs network and a rustup able to install uv's toolchain (cargo
# metadata only; nothing is compiled).
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../vendor/uv/lock.env
source "$REPO_ROOT/vendor/uv/lock.env"
# shellcheck source=licenses-tools.env
source "$REPO_ROOT/scripts/licenses-tools.env"
[[ "$(cargo-about --version)" == "cargo-about ${CARGO_ABOUT_VERSION}" ]] || {
    echo "[uv-licences] ERROR: use cargo-about ${CARGO_ABOUT_VERSION} (scripts/licenses-tools.env)" >&2
    exit 1
}

CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/stokesforge/uv-src"
ARCHIVE="$CACHE/uv-$UV_VERSION.tar.gz"
mkdir -p "$CACHE"
if [[ ! -f "$ARCHIVE" ]]; then
    (cd "$CACHE" && curl -fL --retry 3 -o "$(basename "$ARCHIVE").part" \
        "https://github.com/astral-sh/uv/archive/refs/tags/$UV_VERSION.tar.gz")
    mv "$ARCHIVE.part" "$ARCHIVE"
fi
GOT="$(sha256sum "$ARCHIVE" | cut -d' ' -f1)"
if [[ "$GOT" != "$UV_SOURCE_SHA256" ]]; then
    rm -f "$ARCHIVE"
    echo "[uv-licences] ERROR: source sha256 $GOT, lock $UV_SOURCE_SHA256 (archive removed)" >&2
    exit 1
fi
WORK="$(mktemp -d "$CACHE/work.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
tar -xzf "$ARCHIVE" -C "$WORK"
SRC="$WORK/uv-$UV_VERSION"
[[ -f "$SRC/crates/uv/Cargo.toml" ]] || { echo "[uv-licences] ERROR: unexpected archive layout" >&2; exit 1; }

for entry in linux:x86_64-unknown-linux-gnu windows:x86_64-pc-windows-msvc; do
    platform="${entry%%:*}"
    triple="${entry#*:}"
    out="$REPO_ROOT/vendor/uv/licenses-$platform"
    mkdir -p "$out"
    (cd "$SRC" && cargo about generate --manifest-path crates/uv/Cargo.toml \
        -c "$REPO_ROOT/scripts/uv-about.toml" --locked --fail --target "$triple" \
        "$REPO_ROOT/scripts/uv-licenses.hbs" -o "$out/THIRD-PARTY-LICENSES.txt")
    cp "$SRC/LICENSE-MIT" "$SRC/LICENSE-APACHE" "$out/"
    cat > "$out/versions.env" <<EOF
# Origin of the notices: scripts/uv-licenses.sh, from the uv source tarball below.
LICENSE_UV_VERSION=$UV_VERSION
LICENSE_UV_SOURCE_SHA256=$UV_SOURCE_SHA256
LICENSE_UV_TRIPLE=$triple
EOF
    chmod 644 "$out"/*
    echo "[uv-licences] $platform: $(grep -c '^  - ' "$out/THIRD-PARTY-LICENSES.txt") crate entries"
done
echo "[uv-licences] OK: notices for uv $UV_VERSION written under vendor/uv/"
