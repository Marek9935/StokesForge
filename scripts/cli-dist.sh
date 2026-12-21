#!/usr/bin/env bash
# Headless Linux distribution of the CLI (#71): assembles dist/stokesforge-cli and
# checks from the package: numpy reading, writes, graph, .stf and undo.
#
# `run` starts the Python of the scripts out of process (#639), prepared by the
# uv that travels next to the CLI with the base set (#641): the checks run in an
# emptied environment, with the network cut (a closed proxy port), and no
# interpreter given, so they prove the default case works offline.
set -euo pipefail
# A heavy script: one job of AIDevDesk's build queue when it is installed.
# shellcheck source=buildq.sh
. "$(dirname "${BASH_SOURCE[0]}")/buildq.sh"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$REPO_ROOT/dist/stokesforge-cli"
cd "$REPO_ROOT"
cargo build --locked -p stokesforge-cli --release
TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
[[ "$TARGET_DIR" = /* ]] || TARGET_DIR="$REPO_ROOT/$TARGET_DIR"

rm -rf "$DIST"
mkdir -p "$DIST"
cp "$TARGET_DIR/release/stokesforge-cli" "$DIST/stokesforge-cli"
"$REPO_ROOT/scripts/uv-vendor.sh"
install -m 755 "$REPO_ROOT/vendor/uv/uv" "$DIST/uv"
"$REPO_ROOT/scripts/python-dist-vendor.sh" linux
cp -a "$REPO_ROOT/vendor/uv/python-dist" "$DIST/python-dist"
# Licenses of the code, the resources and the runtime actually delivered (#129).
"$REPO_ROOT/scripts/licenses-dist.sh" "$DIST"

PROBE="$(mktemp -d)"
trap 'rm -rf "$PROBE"' EXIT
cat > "$PROBE/calcul.pyst" <<'PY'
import sys
import numpy as np
assert sys.flags.isolated == 1
book = pyst.create_workbook('Résultats')
sheet = pyst.create_worksheet(book, 'Calcul')
x = pyst.create_column(sheet, 'X')
y = pyst.create_column(sheet, 'Y')
pyst.set_values(x, np.arange(4., dtype=np.float64))
pyst.set_values(y, pyst.column(x)**2)
pyst.plot(y, x, name='Graph1', title='$x^2$')
print('packaged calculation OK')
PY
cat > "$PROBE/lecture.pyst" <<'PY'
y = pyst.resolve('[Résultats]Calcul!Y')
assert pyst.values(y) == (0.,1.,4.,9.)
assert pyst.info(pyst.resolve('[Graph1]'))['kind'] == 'graph'
pyst.set_values(y, [42.])
assert pyst.undo()
assert pyst.values(y) == (0.,1.,4.,9.)
print('packaged reload and undo OK')
PY
# Emptied environment (`env -i`), no interpreter named, the network cut: uv and
# the base set found next to the executable build the Python offline.
offline=(env -i PATH=/usr/bin:/bin HOME="$PROBE" \
    HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9)
"${offline[@]}" "$DIST/stokesforge-cli" run --out "$PROBE/resultat.stf" "$PROBE/calcul.pyst"
"${offline[@]}" "$DIST/stokesforge-cli" run --project "$PROBE/resultat.stf" "$PROBE/lecture.pyst"
echo "[dist] OK: standalone CLI, $(du -sm "$DIST" | cut -f1) MB"
