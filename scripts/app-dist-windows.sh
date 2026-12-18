#!/usr/bin/env bash
# Assembles, VALIDATES and packages the Windows distribution of
# `stokesforge-app` (#332): an Inno Setup installer. Windows counterpart of
# scripts/app-dist.sh. Run it under Git Bash. Prerequisites: Rust
# MSVC, cargo-deny and cargo-about at the versions of scripts/licenses-tools.env,
# Inno Setup 6 (ISCC.exe, looked up through $ISCC, the PATH, then the usual
# installation folders).
#
# Flow: 1. release build; 2. assembly of the staging folder
# (dist/stokesforge-app-windows/); 3. license notices; 4. tests of the staging
# (window opened and closed in an emptied environment); 5. build of the
# installer; 6. test of the installer (installation in a folder with a space and
# an accent, window from the installation, complete uninstallation).
#
# Staging layout: stokesforge-app.exe, stokesforge-ole.exe (the COM server of the
# graph embedded in Word and PowerPoint, #579: the installer registers it), uv.exe
# (the pinned uv, which prepares the Python of scripts and extensions, #639) and
# python-dist/ (the base set: the Python archive and the numpy and scipy wheels,
# so the default case works offline, #641), the notices. The program itself links
# no Python.
#
# Visual C++ runtime (#641): the executables are built with the CRT linked
# statically (`-C target-feature=+crt-static`), so no vcruntime140.dll or
# msvcp140.dll has to be shipped or present on the machine (they used to be
# copied from the embedded Python, gone since #639). uv.exe is built that way
# upstream; the Python archive carries its own vcruntime140*.dll next to
# python.exe and the numpy wheel its msvcp140. The staging check below refuses an
# executable that still imports the dynamic runtime.
#
# Variables: STOKESFORGE_DIST_SKIP_LICENSES=1 (local trial without cargo-about,
# package not publishable), STOKESFORGE_VERSION (default: version of
# stokesforge-app), STOKESFORGE_APP_DIST_AUTOQUIT_MS,
# STOKESFORGE_DIST_SKIP_WINDOW=1 (machine without a desktop, e.g. a Windows
# service: skips opening the window), ISCC.
set -euo pipefail

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) ;;
    *) echo "[dist] ERROR: Windows script, run it under Git Bash" >&2; exit 1 ;;
esac
# Git Bash rewrites the arguments that look like a path (`/DIR=…`,
# `/VERYSILENT`): we turn that off for the calls to ISCC, to the installer and
# to reg.
export MSYS2_ARG_CONV_EXCL='*'

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$REPO_ROOT/dist/stokesforge-app-windows"
AUTOQUIT_MS="${STOKESFORGE_APP_DIST_AUTOQUIT_MS:-1500}"
VERSION="${STOKESFORGE_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO_ROOT/crates/stokesforge-app/Cargo.toml" | head -1)}"

# Emptied environment: only what Windows itself requires and a PATH reduced to
# System32 (no folder of the repository can provide a DLL).
clean_env() {
    env -i SYSTEMROOT="${SYSTEMROOT:-C:\\Windows}" SystemDrive="${SystemDrive:-C:}" \
        TEMP="${TEMP:-C:\\Windows\\Temp}" TMP="${TMP:-C:\\Windows\\Temp}" \
        PATH=/c/Windows/System32:/c/Windows "$@"
}

find_iscc() {
    local candidate
    for candidate in "${ISCC:-}" "$(command -v ISCC.exe 2>/dev/null || true)" \
        "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" \
        "/c/Program Files/Inno Setup 6/ISCC.exe" \
        "${LOCALAPPDATA:-}/Programs/Inno Setup 6/ISCC.exe"; do
        if [[ -n "$candidate" && -x "$candidate" ]]; then
            printf '%s' "$candidate"
            return 0
        fi
    done
    return 1
}
ISCC_BIN="$(find_iscc)" || {
    echo "[dist] ERROR: Inno Setup 6 not found (ISCC.exe); install it or set \$ISCC" >&2
    exit 1
}

cd "$REPO_ROOT"
# The logo (#388): an official build (STOKESFORGE_DIST_LOGO=1) generates the
# icons BEFORE the build, since the application .ico goes into the executable
# (crates/stokesforge-app/build.rs), and since DIST is wiped below. Without the
# variable, the generation does nothing and no icon is requested.
"$REPO_ROOT/scripts/logo-dist.sh" generate
EXE_ICON=""
if [[ "${STOKESFORGE_DIST_LOGO:-0}" == "1" ]]; then
    EXE_ICON="$("$REPO_ROOT/scripts/logo-dist.sh" app-ico)"
fi
export STOKESFORGE_EXE_ICON="$EXE_ICON"
# Static CRT for the shipped executables only (the dev and test builds keep the
# default): RUSTFLAGS is read by this script's two cargo builds below.
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C target-feature=+crt-static"
echo "[dist] release build of stokesforge-app"
cargo build --locked -p stokesforge-app --release --bin stokesforge-app
echo "[dist] release build of stokesforge-ole (COM server of the embedded graph, #579)"
cargo build --locked -p stokesforge-ole --release --bin stokesforge-ole

echo "[dist] assembling $DIST"
rm -rf "$DIST"
mkdir -p "$DIST"
cp target/release/stokesforge-app.exe target/release/stokesforge-ole.exe "$DIST/"
# No dynamic Visual C++ runtime in what we built: its name would be in the import table.
for exe in stokesforge-app.exe stokesforge-ole.exe; do
    if grep -aqiE 'vcruntime140|msvcp140' "$DIST/$exe"; then
        echo "[dist] ERROR: $exe imports the dynamic Visual C++ runtime (static CRT expected)" >&2
        exit 1
    fi
done

# uv and the base set (#641), pinned and sha256-checked by their scripts.
"$REPO_ROOT/scripts/uv-vendor.sh"
install -m 755 "$REPO_ROOT/vendor/uv/uv.exe" "$DIST/uv.exe"
"$REPO_ROOT/scripts/python-dist-vendor.sh" windows
cp -a "$REPO_ROOT/vendor/uv/python-dist" "$DIST/python-dist"

"$REPO_ROOT/scripts/logo-dist.sh" install "$DIST" windows

# STOKESFORGE_DIST_SKIP_LICENSES=1: local trial without cargo-about. The
# package then has no notices: the installer is named "-NO-NOTICES" and is not
# publishable.
SUFFIX=""
if [[ "${STOKESFORGE_DIST_SKIP_LICENSES:-0}" == "1" ]]; then
    echo "[dist] WARNING: license notices NOT delivered (STOKESFORGE_DIST_SKIP_LICENSES=1)" >&2
    cp LICENSE "$DIST/"
    SUFFIX="-NO-NOTICES"
else
    "$REPO_ROOT/scripts/licenses-dist.sh" "$DIST"
fi

echo "[dist] size of $DIST: $(du -sm "$DIST" | cut -f1) MB (uv: $(du -sm "$DIST/uv.exe" | cut -f1) MB, python-dist: $(du -sm "$DIST/python-dist" | cut -f1) MB)"
for needed in uv.exe python-dist/python-version licenses/uv/THIRD-PARTY-LICENSES.txt licenses/uv/SOURCES.txt \
    licenses/python/LICENSE.txt licenses/numpy/LICENSE.txt licenses/scipy/LICENSE.txt; do
    if [[ "${STOKESFORGE_DIST_SKIP_LICENSES:-0}" == "1" && "$needed" == licenses/* ]]; then continue; fi
    [[ -s "$DIST/$needed" ]] || { echo "[dist] ERROR: $needed missing from the staging" >&2; exit 1; }
done
# The packaged uv runs in the emptied environment (static CRT: no runtime DLL needed).
clean_env "$DIST/uv.exe" --version | grep -q "^uv $(sed -n 's/^UV_VERSION=//p' "$REPO_ROOT/vendor/uv/lock.env")" \
    || { echo "[dist] ERROR: the packaged uv.exe does not run or is not the pinned version" >&2; exit 1; }

# --- Tests of the staging ---------------------------------------------------
# Opens the window of <exe> in an emptied environment and checks that the first
# opening wrote the demonstration and the marker (#333).
check_window() {
    # Throwaway configuration folder (#333): with no argument, the first opening
    # writes the demonstration into `demo.stf` of this folder and opens it; this
    # is the production path that the packaged window tests, without touching the
    # real %APPDATA%.
    local exe="$1" config_dir
    config_dir="$(mktemp -d)"
    echo "[dist] packaged window ($exe), auto-close after ${AUTOQUIT_MS} ms"
    STOKESFORGE_APP_AUTOQUIT_MS="$AUTOQUIT_MS" clean_env \
        STOKESFORGE_CONFIG_DIR="$(cygpath -w "$config_dir")" \
        STOKESFORGE_APP_AUTOQUIT_MS="$AUTOQUIT_MS" "$exe"
    if [[ ! -s "$config_dir/demo.stf" ]] || ! grep -q '"first_run_done": true' "$config_dir/preferences.json" 2>/dev/null; then
        echo "[dist] ERROR: the first opening did not write demo.stf and the marker in $config_dir" >&2
        rm -rf "$config_dir"
        exit 1
    fi
    rm -rf "$config_dir"
}
if [[ "${STOKESFORGE_DIST_SKIP_WINDOW:-0}" == "1" ]]; then
    echo "[dist] WARNING: opening the window skipped (STOKESFORGE_DIST_SKIP_WINDOW=1)" >&2
else
    check_window "$DIST/stokesforge-app.exe"
fi

# --- Installer --------------------------------------------------------------
SETUP="$REPO_ROOT/dist/StokesForge-${VERSION}${SUFFIX}-windows-setup.exe"
echo "[dist] building installer $VERSION ($ISCC_BIN)"
rm -f "$SETUP"
# #388: an official build adds the logo defines (setup icon, .stf icon).
LOGO_DEFINES=()
if [[ "${STOKESFORGE_DIST_LOGO:-0}" == "1" ]]; then
    LOGO_DEFINES=("/DLogoDir=$(cygpath -w "$(dirname "$("$REPO_ROOT/scripts/logo-dist.sh" app-ico)")")")
fi
"$ISCC_BIN" /Q "/DAppVersion=$VERSION" "/DSuffix=$SUFFIX" "/DSourceDir=$(cygpath -w "$DIST")" \
    "/DOutputDir=$(cygpath -w "$REPO_ROOT/dist")" "${LOGO_DEFINES[@]}" "$(cygpath -w "$REPO_ROOT/scripts/stokesforge.iss")"
# The script must still compile with no logo define (what a build without
# the logo does); /O- writes no output.
"$ISCC_BIN" /Q /O- "/DAppVersion=$VERSION" "/DSourceDir=$(cygpath -w "$DIST")" \
    "$(cygpath -w "$REPO_ROOT/scripts/stokesforge.iss")" \
    || { echo "[dist] ERROR: stokesforge.iss does not compile without the logo defines" >&2; exit 1; }
[[ -s "$SETUP" ]] || { echo "[dist] ERROR: installer missing: $SETUP" >&2; exit 1; }
echo "[dist] installer: $SETUP ($(du -sm "$SETUP" | cut -f1) MB)"

# Test of the installer: folder with a space and an accent, per user, window
# from the installation, .stf association, complete uninstallation.
WORK="$(mktemp -d)"
INSTALL="$WORK/Stokes Forgé"
"$SETUP" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER \
    "/DIR=$(cygpath -w "$INSTALL")" "/LOG=$(cygpath -w "$WORK/install.log")"
for expected in stokesforge-app.exe stokesforge-ole.exe LICENSE uv.exe python-dist/python-version unins000.exe; do
    [[ -e "$INSTALL/$expected" ]] || { echo "[dist] ERROR: $expected missing from the installation" >&2; exit 1; }
done
if [[ "${STOKESFORGE_DIST_LOGO:-0}" == "1" ]]; then
    for expected in share/icons/hicolor/256x256/apps/stokesforge.png stokesforge-project.ico; do
        [[ -e "$INSTALL/$expected" ]] || { echo "[dist] ERROR: $expected (logo) missing from the installation" >&2; exit 1; }
    done
    reg query 'HKCU\Software\Classes\StokesForge.Project\DefaultIcon' >/dev/null \
        || { echo "[dist] ERROR: .stf icon missing from the registry" >&2; exit 1; }
fi
if [[ "${STOKESFORGE_DIST_SKIP_WINDOW:-0}" != "1" ]]; then
    check_window "$INSTALL/stokesforge-app.exe"
fi
reg query 'HKCU\Software\Classes\StokesForge.Project\shell\open\command' >/dev/null \
    || { echo "[dist] ERROR: .stf association missing from the registry" >&2; exit 1; }
# Graph object of Word and PowerPoint (#579): the class in BOTH registry views
# (a 32-bit Office reads the 32-bit one), its server pointing at the installed
# exe, the ProgIDs. `reg query /reg:64|/reg:32` reads each view.
OLE_CLSID='{5A3F9C10-7B2E-4D18-9E6A-0C5F2B7D1E44}'
for view in 64 32; do
    server="$(reg query "HKCU\\Software\\Classes\\CLSID\\$OLE_CLSID\\LocalServer32" "/reg:$view" 2>/dev/null)" \
        || { echo "[dist] ERROR: graph object class missing from the $view-bit registry view" >&2; exit 1; }
    case "$server" in
        *stokesforge-ole.exe*) ;;
        *) echo "[dist] ERROR: LocalServer32 of the graph object does not name stokesforge-ole.exe ($view-bit view): $server" >&2; exit 1 ;;
    esac
done
for key in StokesForge.Graph.1 StokesForge.Graph.1\\CLSID StokesForge.Graph StokesForge.Graph\\CurVer; do
    reg query "HKCU\\Software\\Classes\\$key" >/dev/null 2>&1 \
        || { echo "[dist] ERROR: $key missing from the registry" >&2; exit 1; }
done
"$INSTALL/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
# The uninstaller relaunches itself from a temporary folder: wait for it to finish.
for _ in $(seq 1 60); do
    [[ -e "$INSTALL" ]] || break
    sleep 1
done
[[ ! -e "$INSTALL" ]] || { echo "[dist] ERROR: incomplete uninstallation: $INSTALL" >&2; ls "$INSTALL" >&2; exit 1; }
if reg query 'HKCU\Software\Classes\StokesForge.Project' >/dev/null 2>&1; then
    echo "[dist] ERROR: .stf keys left in the registry after uninstallation" >&2
    exit 1
fi
for view in 64 32; do
    if reg query "HKCU\\Software\\Classes\\CLSID\\$OLE_CLSID" "/reg:$view" >/dev/null 2>&1; then
        echo "[dist] ERROR: graph object class left in the $view-bit registry view after uninstallation" >&2
        exit 1
    fi
done
for key in StokesForge.Graph.1 StokesForge.Graph; do
    if reg query "HKCU\\Software\\Classes\\$key" >/dev/null 2>&1; then
        echo "[dist] ERROR: $key left in the registry after uninstallation" >&2
        exit 1
    fi
done
rm -rf "$WORK"

echo "[dist] OK: staging opened, installer installed, verified then uninstalled (code 0)"
