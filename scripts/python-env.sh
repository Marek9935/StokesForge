#!/usr/bin/env bash
# The environment of every build that links the vendored Python (#616: shared by
# scripts/python-test.sh and scripts/extension-bench.sh). SOURCE it, do not run it.
#
# Three things to set, and nothing more:
#   - PYO3_CONFIG_FILE: where PyO3 finds libpython at COMPILE time (pitfall no. 1);
#   - RUSTFLAGS -rpath: where the binary finds libpython at RUN time
#     (pitfall no. 2). Here the rpath is absolute: the binary is not
#     distributed; the distribution is what uses $ORIGIN;
#   - STOKESFORGE_PYTHON_HOME: the embedded prefix, for tests only.
# Needs REPO_ROOT, set by the caller.

PREFIX="$REPO_ROOT/vendor/python/extracted/python"

PYO3_CONFIG_FILE="$("$REPO_ROOT/scripts/python-config.sh")"
export PYO3_CONFIG_FILE
# Only the crates built by the sourcing script get this rpath: it is not
# imposed on any other crate of the repository.
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
        # Windows (#332): no rpath; python312.dll is found through PATH.
        export PATH="$PREFIX:$PATH" ;;
    *)
        export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-rpath,$PREFIX/lib" ;;
esac
export STOKESFORGE_PYTHON_HOME="$PREFIX"
