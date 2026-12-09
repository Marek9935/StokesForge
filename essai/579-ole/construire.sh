#!/usr/bin/env bash
# Builds the #579 trial for Windows inside the throwaway container, offline.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
podman run --rm --network=none --security-opt label=disable \
  -v /home/aliocha/.rustup/toolchains/stable-x86_64-unknown-linux-gnu:/rust:ro -v "$HOME/.cargo/registry:/cargo/registry" -v "$here:/w" \
  -e CARGO_HOME=/cargo -e RUSTC=/rust/bin/rustc -e CARGO_TARGET_DIR=/w/target-win -w /w/src sf579-essai \
  /rust/bin/cargo build --offline --release --target x86_64-pc-windows-gnu "$@"
