#!/usr/bin/env bash
# Delivers the notices of the base set (#641) into an assembled package that
# carries `python-dist/` (the Python archive and the numpy and scipy wheels);
# does nothing for a package without it. Writes under <pkg>/licenses/:
#   python/   the native-library notices of python-build-standalone
#             (vendor/uv/python-licenses-<platform>/), plus LICENSE.txt of the
#             CPython actually packaged, read from the shipped archive
#   numpy/    every text of the numpy wheel's .dist-info/licenses
#   scipy/    LICENSE.txt of the scipy wheel (it carries its native libraries')
# Refuses notices recorded for another Python, release or platform than the lock
# (vendor/uv/lock.env). Called by scripts/licenses-dist.sh; tested by
# scripts/licenses-test.sh.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -eq 1 && -d "$1" ]] || {
    echo "Usage: scripts/licenses-python-dist.sh <assembled package directory>" >&2
    exit 1
}
PACKAGE_DIR="$(cd "$1" && pwd)"
DIST="$PACKAGE_DIR/python-dist"
[[ -d "$DIST" ]] || exit 0
# Git Bash on Windows has `python`, not `python3` (#627): the wheel extraction needs it.
# shellcheck source=python3-fallback.sh
. "$REPO_ROOT/scripts/python3-fallback.sh"
# shellcheck source=../vendor/uv/lock.env
source "$REPO_ROOT/vendor/uv/lock.env"

if [[ -f "$PACKAGE_DIR/uv.exe" ]]; then
    PLATFORM=windows; TRIPLE=x86_64-pc-windows-msvc; SUFFIX=WINDOWS_X86_64
else
    PLATFORM=linux; TRIPLE=x86_64-unknown-linux-gnu; SUFFIX=LINUX_X86_64
fi
NOTICES_DIR="$REPO_ROOT/vendor/uv/python-licenses-$PLATFORM"
[[ -f "$NOTICES_DIR/versions.env" ]] || {
    echo "[licences] ERROR: vendor/uv/python-licenses-$PLATFORM is missing" >&2
    exit 1
}
# shellcheck source=../vendor/uv/python-licenses-linux/versions.env
source "$NOTICES_DIR/versions.env"
if [[ "$PYTHON_VERSION" != "$LICENSE_PYTHON_VERSION" || "$PBS_RELEASE" != "$LICENSE_PBS_RELEASE" ||
      "$TRIPLE" != "$LICENSE_PBS_TRIPLE" ]]; then
    echo "[licences] ERROR: update vendor/uv/python-licenses-$PLATFORM to match the Python lock" >&2
    exit 1
fi
[[ "$(tr -d '[:space:]' < "$DIST/python-version")" == "$PYTHON_VERSION" ]] || {
    echo "[licences] ERROR: python-dist/python-version differs from the lock ($PYTHON_VERSION)" >&2
    exit 1
}

ARCHIVE="$DIST/python/$PBS_RELEASE/cpython-${PYTHON_VERSION}+${PBS_RELEASE}-${TRIPLE}-install_only_stripped.tar.gz"
numpy_name="WHEEL_NUMPY_$SUFFIX"; scipy_name="WHEEL_SCIPY_$SUFFIX"
NUMPY_WHEEL="$DIST/wheels/${!numpy_name}"
SCIPY_WHEEL="$DIST/wheels/${!scipy_name}"
for shipped in "$ARCHIVE" "$NUMPY_WHEEL" "$SCIPY_WHEEL"; do
    [[ -s "$shipped" ]] || {
        echo "[licences] ERROR: base set file missing from the package: $shipped" >&2
        exit 1
    }
done

WORK="$(mktemp -d "$PACKAGE_DIR/.licenses-python-XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
# CPython's own text: from the archive that is shipped.
member="$(tar -tzf "$ARCHIVE" | grep -E '^python/(lib/python[0-9.]+/)?LICENSE\.txt$' | head -1)"
[[ -n "$member" ]] || {
    echo "[licences] ERROR: no LICENSE.txt in the shipped Python archive" >&2
    exit 1
}
tar -xzOf "$ARCHIVE" "$member" > "$WORK/LICENSE.txt"
python3 -I -m zipfile -e "$(python_path "$NUMPY_WHEEL")" "$(python_path "$WORK/numpy")"
python3 -I -m zipfile -e "$(python_path "$SCIPY_WHEEL")" "$(python_path "$WORK/scipy")"
NUMPY_LICENSES="$(echo "$WORK"/numpy/numpy-*.dist-info/licenses)"
SCIPY_LICENSE="$(echo "$WORK"/scipy/scipy-*.dist-info/LICENSE.txt)"
for notice in "$WORK/LICENSE.txt" "$NUMPY_LICENSES/LICENSE.txt" "$SCIPY_LICENSE"; do
    [[ -s "$notice" ]] || {
        echo "[licences] ERROR: notice missing from the shipped base set: $notice" >&2
        exit 1
    }
done

mkdir -p "$PACKAGE_DIR/licenses/python" "$PACKAGE_DIR/licenses/numpy" "$PACKAGE_DIR/licenses/scipy"
cp "$NOTICES_DIR"/LICENSE.*.txt "$NOTICES_DIR/README.md" "$NOTICES_DIR/provenance.json" "$PACKAGE_DIR/licenses/python/"
cp "$WORK/LICENSE.txt" "$PACKAGE_DIR/licenses/python/LICENSE.txt"
cp -a "$NUMPY_LICENSES/." "$PACKAGE_DIR/licenses/numpy/"
cp "$SCIPY_LICENSE" "$PACKAGE_DIR/licenses/scipy/LICENSE.txt"
echo "[licences] OK: base set notices (Python $PYTHON_VERSION, numpy, scipy) delivered in $PACKAGE_DIR/licenses"
