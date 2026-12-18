#!/usr/bin/env bash
# Refusal witnesses: an incomplete delivery, stale notices and an out-of-policy
# license must fail before a false green result is delivered.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROBE_DIR="$(mktemp -d)"
trap 'rm -rf "$PROBE_DIR"' EXIT

# A delivery into a folder that does not exist is refused (usage).
if "$REPO_ROOT/scripts/licenses-dist.sh" "$PROBE_DIR/no-such-package" > "$PROBE_DIR/usage.log" 2>&1; then
    echo "[licences] ERROR: a delivery into a missing folder was accepted" >&2
    exit 1
fi
grep -Fq 'Usage: scripts/licenses-dist.sh' "$PROBE_DIR/usage.log"

# uv notices (#641): absent uv = nothing delivered; present = delivered;
# notices of another uv version = refused (both platforms).
mkdir -p "$PROBE_DIR/uvrepo/scripts" "$PROBE_DIR/uvrepo/vendor/uv"
cp "$REPO_ROOT/scripts/licenses-uv.sh" "$PROBE_DIR/uvrepo/scripts/"
cp "$REPO_ROOT/vendor/uv/lock.env" "$PROBE_DIR/uvrepo/vendor/uv/"
cp -a "$REPO_ROOT/vendor/uv/licenses-linux" "$REPO_ROOT/vendor/uv/licenses-windows" "$PROBE_DIR/uvrepo/vendor/uv/"
mkdir -p "$PROBE_DIR/uv-none"
"$PROBE_DIR/uvrepo/scripts/licenses-uv.sh" "$PROBE_DIR/uv-none" > /dev/null
[[ ! -e "$PROBE_DIR/uv-none/licenses" ]] || {
    echo "[licences] ERROR: uv notices delivered into a package without uv" >&2
    exit 1
}
for entry in linux:uv windows:uv.exe; do
    platform="${entry%%:*}"; binary="${entry#*:}"
    mkdir -p "$PROBE_DIR/uv-$platform"
    : > "$PROBE_DIR/uv-$platform/$binary"
    "$PROBE_DIR/uvrepo/scripts/licenses-uv.sh" "$PROBE_DIR/uv-$platform" > /dev/null
    for notice in THIRD-PARTY-LICENSES.txt LICENSE-MIT LICENSE-APACHE; do
        [[ -s "$PROBE_DIR/uv-$platform/licenses/uv/$notice" ]] || {
            echo "[licences] ERROR: uv notice $notice not delivered ($platform)" >&2
            exit 1
        }
    done
    sed -i 's/^LICENSE_UV_VERSION=.*/LICENSE_UV_VERSION=0.0.0/' "$PROBE_DIR/uvrepo/vendor/uv/licenses-$platform/versions.env"
    rm -rf "$PROBE_DIR/uv-$platform/licenses"
    if "$PROBE_DIR/uvrepo/scripts/licenses-uv.sh" "$PROBE_DIR/uv-$platform" > "$PROBE_DIR/uv-stale-$platform.log" 2>&1; then
        echo "[licences] ERROR: stale uv notices were accepted ($platform)" >&2
        exit 1
    fi
    grep -Fq "update vendor/uv/licenses-$platform" "$PROBE_DIR/uv-stale-$platform.log"
done

mkdir -p "$PROBE_DIR/repo/scripts" "$PROBE_DIR/repo/vendor/crate-license-notices"
cp "$REPO_ROOT/scripts/licenses-rust.sh" "$PROBE_DIR/repo/scripts/"
cp "$REPO_ROOT/vendor/crate-license-notices/"{checksums.sha256,NOTICE.txt,provenance.json} \
    "$PROBE_DIR/repo/vendor/crate-license-notices/"
echo 'stale lock' > "$PROBE_DIR/repo/Cargo.lock"
if "$PROBE_DIR/repo/scripts/licenses-rust.sh" "$PROBE_DIR/notices.txt" > "$PROBE_DIR/lock.log" 2>&1; then
    echo "[licences] ERROR: supplements for another lock were accepted" >&2
    exit 1
fi
grep -Fq 'update the supplementary notices to match Cargo.lock' "$PROBE_DIR/lock.log"

# The notices file is readable by everyone (#486): mktemp makes it 600 and the
# mv used to keep it. A fake cargo-about stands in for the real generator.
mkdir -p "$PROBE_DIR/fakebin" "$PROBE_DIR/repo-ok/scripts" "$PROBE_DIR/repo-ok/vendor/crate-license-notices"
cat > "$PROBE_DIR/fakebin/cargo-about" <<'SH'
#!/bin/sh
echo "cargo-about $FAKE_ABOUT_VERSION"
SH
cat > "$PROBE_DIR/fakebin/cargo" <<'SH'
#!/bin/sh
# cargo about generate ... -o <file>
while [ $# -gt 0 ]; do
    if [ "$1" = -o ]; then echo "generated notices" >> "$2"; fi
    shift
done
SH
chmod +x "$PROBE_DIR/fakebin/cargo" "$PROBE_DIR/fakebin/cargo-about"
cp "$REPO_ROOT/scripts/licenses-rust.sh" "$REPO_ROOT/scripts/licenses-tools.env" "$PROBE_DIR/repo-ok/scripts/"
cp "$REPO_ROOT/Cargo.lock" "$PROBE_DIR/repo-ok/"
cp "$REPO_ROOT/vendor/crate-license-notices/"{checksums.sha256,NOTICE.txt,provenance.json} \
    "$PROBE_DIR/repo-ok/vendor/crate-license-notices/"
FAKE_ABOUT_VERSION="$(sed -n 's/^CARGO_ABOUT_VERSION=//p' "$REPO_ROOT/scripts/licenses-tools.env" | tr -d '"')"
export FAKE_ABOUT_VERSION
PATH="$PROBE_DIR/fakebin:$PATH" "$PROBE_DIR/repo-ok/scripts/licenses-rust.sh" "$PROBE_DIR/ok/notices.txt" > "$PROBE_DIR/ok.log" 2>&1 \
    || { cat "$PROBE_DIR/ok.log" >&2; exit 1; }
if [[ "$(stat -c %a "$PROBE_DIR/ok/notices.txt")" != 644 ]]; then
    echo "[licences] ERROR: the notices file is not readable by everyone (mode $(stat -c %a "$PROBE_DIR/ok/notices.txt"))" >&2
    exit 1
fi

mkdir -p "$PROBE_DIR/crate/src"
cat > "$PROBE_DIR/crate/Cargo.toml" <<'TOML'
[package]
name = "licence-interdite"
version = "0.1.0"
license = "GPL-2.0-only"
TOML
: > "$PROBE_DIR/crate/src/lib.rs"
if cargo deny --offline --manifest-path "$PROBE_DIR/crate/Cargo.toml" \
    --config "$REPO_ROOT/deny.toml" check licenses > "$PROBE_DIR/rejected.log" 2>&1; then
    echo "[licences] ERROR: an out-of-policy license was accepted" >&2
    exit 1
fi
grep -Fq 'error[rejected]' "$PROBE_DIR/rejected.log"
echo "[licences] OK: missing folder, supplements for another lock, uv notices (delivered, stale refused), unreadable output and out-of-policy license refused"
