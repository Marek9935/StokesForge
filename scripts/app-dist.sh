#!/usr/bin/env bash
# Assembles and VALIDATES the standalone distribution of the `stokesforge-app`
# window.
#
# If this script exits 0, from a packaged binary (not from `cargo run`): the
# `stokesforge-app` window opens and closes cleanly in an emptied environment,
# the first opening writes the demonstration, and the notices are delivered.
#
# No Python travels with the program since #639: scripts and extensions run in a
# separate, uv-managed Python, which a later package carries (#641). The program
# itself links no Python, so there is no `lib/python`, no libpython and no rpath
# to prove.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$REPO_ROOT/dist/stokesforge-app"
AUTOQUIT_MS="${STOKESFORGE_APP_DIST_AUTOQUIT_MS:-1500}"

# --- 1. Build ---------------------------------------------------------------
echo "[dist] release build of stokesforge-app"
cd "$REPO_ROOT"
cargo build --locked -p stokesforge-app --release --bin stokesforge-app

# --- 2. Assembly ------------------------------------------------------------
echo "[dist] assembling $DIST"
rm -rf "$DIST"
mkdir -p "$DIST"

cp "$REPO_ROOT/target/release/stokesforge-app" "$DIST/stokesforge-app"

# The logo (#388): only an official build (STOKESFORGE_DIST_LOGO=1) carries it,
# generated at each release from the SVG and installed where the application
# and install.sh read it. Without the variable, both calls do nothing.
"$REPO_ROOT/scripts/logo-dist.sh" generate
"$REPO_ROOT/scripts/logo-dist.sh" install "$DIST" linux

# Licenses of the code, the resources and the runtime actually delivered (#129).
"$REPO_ROOT/scripts/licenses-dist.sh" "$DIST"

TAILLE="$(du -sm "$DIST" | cut -f1)"
echo "[dist] size of $DIST: ${TAILLE} MB"

# --- 3. Proof that the packaged window opens and closes --------------------
#
# Cleaned environment (`env -i`): minimal PATH and HOME, plus the strict
# minimum for a real window to open on THIS machine: a window needs a display
# server.
#
# `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR` are deliberately ABSENT from this
# environment: on this machine (GNOME/Wayland session), the close scheduled by
# `STOKESFORGE_APP_AUTOQUIT_MS` never wakes the `winit` event loop under its
# Wayland plugin; the process stays indefinitely in `ep_poll`, observed with a
# direct `cargo run` (`timeout 90` with no output). The same binary, under
# Xwayland (`DISPLAY` without `WAYLAND_DISPLAY`), opens and closes normally
# (code 0, a few seconds): so this is a limit of the `winit`/`eframe` Wayland
# plugin on THIS compositor, not a defect of `stokesforge-app`. Forcing
# Xwayland here is the most honest workaround until it is investigated on the
# `eframe` side; see the report of task 5.6 for the detail.
if [[ -z "${DISPLAY:-}" ]]; then
    echo "[dist] ERROR: DISPLAY is not set; an accessible X11/Xwayland server is required" >&2
    exit 1
fi

# Throwaway configuration folder (#333): with no argument, the first opening
# writes the demonstration into `demo.stf` of this folder and opens it; this
# is the production path that the packaged window tests, without touching the
# machine's real profile.
CONFIG_DIR="$(mktemp -d)"
trap 'rm -rf "$CONFIG_DIR"' EXIT

echo "[dist] running in a cleaned environment, STOKESFORGE_APP_AUTOQUIT_MS=$AUTOQUIT_MS"
set +e
env -i PATH=/usr/bin:/bin HOME=/tmp \
       DISPLAY="$DISPLAY" XAUTHORITY="${XAUTHORITY:-}" \
       STOKESFORGE_CONFIG_DIR="$CONFIG_DIR" \
       STOKESFORGE_APP_AUTOQUIT_MS="$AUTOQUIT_MS" \
       "$DIST/stokesforge-app" 2>&1 | tee "$DIST/../stokesforge-app-run.log"
CODE="${PIPESTATUS[0]}"
set -e

if [[ "$CODE" -ne 0 ]]; then
    echo "[dist] ERROR: the packaged window exited with code $CODE (expected 0)" >&2
    exit 1
fi

# An installed logo that cannot be decoded only degrades the window (invariant
# 10), so the exit code stays 0: the run log tells (#388).
if grep -q 'cannot decode the logo' "$DIST/../stokesforge-app-run.log"; then
    echo "[dist] ERROR: the packaged window could not decode its logo (see stokesforge-app-run.log)" >&2
    exit 1
fi

# The first opening offered the demonstration: the file exists and the marker
# is set (#333).
if [[ ! -s "$CONFIG_DIR/demo.stf" ]] || ! grep -q '"first_run_done": true' "$CONFIG_DIR/preferences.json" 2>/dev/null; then
    echo "[dist] ERROR: the first opening did not write demo.stf and the marker in $CONFIG_DIR" >&2
    exit 1
fi

echo "[dist] OK: packaged window opened then closed cleanly (code 0), ${TAILLE} MB"
