#!/usr/bin/env bash
# Runs the trial under Wine in the throwaway container: essai-wine.sh <args of conteneur.exe>
here="$(cd "$(dirname "$0")" && pwd)"
podman rm -f sf579w >/dev/null 2>&1
timeout 280 podman run --name sf579w --rm --network=none --security-opt label=disable -v "$here:/w:ro" -v "$here/../558-etude/ole/files:/kit:ro" -v "$here/fichiers:/f:ro" -e LIM -e WINEDEBUG="${WINEDEBUG:--all}" sf579-wine bash -c '
  mkdir -p /t/retour; cp /w/target-win/x86_64-pc-windows-gnu/release/*.exe /t; cd /t
  # Wine reads the classes of the machine only, not those of the user: copy the registration there (test only).
  wine ./stokesforge-ole-essai.exe --install
  for k in "CLSID\\{5A3F9C10-7B2E-4D18-9E6A-0C5F2B7D1E44}" StokesForge.Graph.1 StokesForge.Graph; do wine reg copy "HKCU\\Software\\Classes\\$k" "HKLM\\Software\\Classes\\$k" /s /f; done
  timeout ${LIM:-240} wine ./conteneur.exe "$@"; echo "exit $?"
  echo "--- log"; find /t/retour -name journal.txt -exec tail -n '"${LOGN:-60}"' {} \; ' _ "$@"
podman rm -f sf579w >/dev/null 2>&1
