# Notices of the Python of the base set

These texts come from the `python/licenses/` directory of the official full
archive **CPython 3.12.16, python-build-standalone 20261215, x86_64-unknown-linux-gnu,
pgo+lto**. The `install_only_stripped` archive that the packages ship
(`python-dist/`, #641) keeps CPython's text in `lib/python3.12/LICENSE.txt` but
not the notices of its native libraries. The files are copied in full,
untranslated.

[Original release](https://github.com/astral-sh/python-build-standalone/releases/tag/20261215).
`provenance.json` keeps the name and SHA-256 of the full archive and the license
indications of its `PYTHON.json`. They are upstream indications and include the
notices of components that not every module uses (for example the Tcl/Tk and X11
libraries of `tkinter`, or `zlib-ng` beside `zlib`).

`scripts/licenses-python-dist.sh` delivers these texts into a package that carries
`python-dist/`, with the `LICENSE.txt` of the CPython actually packaged and the
license texts of the numpy and scipy wheels, and refuses notices whose version,
release or platform differ from `vendor/uv/lock.env`.

When changing `PYTHON_VERSION` or `PBS_RELEASE` in `vendor/uv/lock.env`:

1. Fetch the full archive of the new release for each platform
   (`cpython-<version>+<release>-<triple>-pgo+lto-full.tar.zst` on Linux,
   `...-pgo-full.tar.zst` on Windows) and check the libraries actually shipped.
2. Replace these texts with those of its `python/licenses/`, refresh
   `provenance.json` and `versions.env`.
