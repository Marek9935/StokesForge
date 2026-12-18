#!/usr/bin/env bash
# Headless Linux distribution of the CLI (#71): assembles dist/stokesforge-cli and
# checks from the package: numpy reading, writes, graph, .stf and undo.
#
# No Python travels with the CLI since #639: `run` starts the Python of the
# scripts out of process. A later package carries the uv-managed Python (#641);
# until then the checks use the test interpreter of scripts/python-env.sh,
# passed through STOKESFORGE_SCRIPT_PYTHON.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/python-env.sh
source "$REPO_ROOT/scripts/python-env.sh"
DIST="$REPO_ROOT/dist/stokesforge-cli"
cd "$REPO_ROOT"
cargo build --locked -p stokesforge-cli --release
TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
[[ "$TARGET_DIR" = /* ]] || TARGET_DIR="$REPO_ROOT/$TARGET_DIR"

rm -rf "$DIST"
mkdir -p "$DIST"
cp "$TARGET_DIR/release/stokesforge-cli" "$DIST/stokesforge-cli"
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
# Emptied environment (`env -i`): the interpreter is named by the variable only.
env -i PATH=/usr/bin:/bin HOME="$PROBE" \
    STOKESFORGE_SCRIPT_PYTHON="$STOKESFORGE_SCRIPT_PYTHON" \
    "$DIST/stokesforge-cli" run --out "$PROBE/resultat.stf" "$PROBE/calcul.pyst"
env -i PATH=/usr/bin:/bin HOME="$PROBE" \
    STOKESFORGE_SCRIPT_PYTHON="$STOKESFORGE_SCRIPT_PYTHON" \
    "$DIST/stokesforge-cli" run --project "$PROBE/resultat.stf" "$PROBE/lecture.pyst"
echo "[dist] OK: standalone CLI, $(du -sm "$DIST" | cut -f1) MB"
