# License and extension interfaces

Copyright © 2026 Aliocha Skrzypczak. The original StokesForge code of the
`main` branch is distributed under the **GNU GPL version 3 or later**, with no
additional permission (#348). The official text of the GPLv3 is reproduced
without modification in [`LICENSE`](../LICENSE). Third-party components keep
their licenses. This decision does not change the status of the `legacy-python`
tag, the old Python/Qt version, nor that of the versions before this change.

The GPL allows commercial distributions; the distribution of the program or of
a modified version must respect its conditions, notably the supply of the
corresponding source code.

## The logo

Everything in `assets/logo/` (the logo in all its versions, drafts, boards,
tokens, generator scripts) is under GPL-3.0-or-later like the code (#450; notice
in [`assets/logo/LICENSE`](../assets/logo/LICENSE)). Its source form is the SVG
and the generators beside them. From #444 until #450 this folder carried an
"all rights reserved" notice.

Packaged builds carry the logo: `scripts/logo-dist.sh`, only when
`STOKESFORGE_DIST_LOGO=1` (the jobs `release-linux` and `dist-windows`),
generates the PNG and `.ico` files with the crate `stokesforge-logo-gen`, and
nothing generated is committed. A plain `cargo build` has no logo. This is a
packaging choice, not a legal one.

## Additional permission: withdrawn, can be requested

Version 1.0.0 carried an extension exception for `pyst` (#129, section 7 of
the GPLv3). It is withdrawn (#348): no request justified it, and it has
drafting defects (reference to a document that is not delivered, a moving
list). A recipient of 1.0.0 keeps the rights of that version; the following
versions are under pure GPL.

A use that the GPL does not cover, for example a proprietary connector from an
instrument maker, is handled by an additional permission or a separate license,
granted in writing on request. It assumes that the author holds or can grant
the rights on all the code concerned. Without a **license CLA** (the contributor
keeps their copyright and allows redistribution under other conditions), that
holds only for code written by the author. Pure GPL is enough to distribute and
to sell support, maintenance or custom development. An instrument maker's
proprietary connector should be a separate program talking to StokesForge
through an out-of-process protocol (local socket, stdin/stdout, files) or a
`pyst` script for internal use; an in-process Rust plugin is ruled out (no
stable Rust ABI, and the case most likely to be a derivative work). That
protocol is designed when an instrument maker asks for it. A proprietary
`pyst` script distributed to third parties is the one unclear case. The CLA was
not adopted (#361); whether to require one, or an additional permission, is
decided before the first external contribution is merged. Drafting a CLA or a
permission goes through a lawyer.

## Extensions as separate processes (#616)

An extension of #616 is a Python file that StokesForge runs in a **process of its
own** (a Python child run by a uv-managed Python, crate `stokesforge-extensions`, #638; the console and the script files run the same way since #639),
which talks to the application over a framed protocol on its standard streams:
columns go in as numbers, values come out, and nothing names a project node.
The boundary exists for robustness (a crash or an endless loop costs one
process); it is not a licensing statement. No additional permission covers an
extension: the open question above (a proprietary script distributed to third
parties) is unchanged and is decided with a lawyer, not in code.

## Cargo metadata

The workspace declares `GPL-3.0-or-later`; the twenty-four crates inherit
`license`. The text is `LICENSE`.

The Apache-2.0 licenses of `vendor/winit` and MIT of
`vendor/smithay-clipboard` remain intact, including for the local modifications
described in [`vendor/winit/STOKESFORGE.md`](../vendor/winit/STOKESFORGE.md).

## Third-party licenses and distribution

The policy [`deny.toml`](../deny.toml) checks all platforms and Cargo
features, including the test dependencies, without compiling. The accepted licenses
are explicit. MPL-2.0 (`option-ext` 0.2.0, and `colored` 2.2.0, pulled in only by the
`egui_kittest` → `dify` interface tests and never shipped) and Ubuntu-font-1.0
(`epaint_default_fonts` 0.36.2) are allowed only for these versions.
The six font families of `vendor/fonts` each carry their OFL-1.1;
the Noto Sans pair also includes its italic face. Phosphor carries its MIT notice.
The fonts embedded by egui also have supplementary notices
in `vendor/epaint-default-fonts/`, notably Bitstream Vera for Hack,
absent from the Cargo metadata. Their provenance is verified separately;
the check of the manifests does not replace that of the resources.
The manifest of `brotli-decompressor` 5.0.3 announces MIT, but its `LICENSE`
carries BSD-3-Clause: both tools clarify it with the fingerprint of this text.

Installation of the pinned tools, from the root:

```sh
source scripts/licenses-tools.env
cargo install cargo-deny --locked --version "$CARGO_DENY_VERSION"
cargo install cargo-about --locked --features cli --version "$CARGO_ABOUT_VERSION"
cargo deny --locked check licenses
```

`cargo-about` produces the texts from `Cargo.lock` and
[`about.toml`](../about.toml), with the template
[`scripts/licenses.hbs`](../scripts/licenses.hbs). The CI job `licenses`
is automatic and blocking: it runs the check then generates the notices,
kept as an artifact. It also exercises the refusal witnesses of
`scripts/licenses-test.sh` (missing/stale notices, different Cargo lock,
forbidden license).

[`scripts/licenses-rust.sh`](../scripts/licenses-rust.sh) produces the same
report in CI and in the distributions. It adds the notices/copyrights
missing from the crates.io packages, kept in
[`vendor/crate-license-notices/`](../vendor/crate-license-notices/README.md)
with their exact references and fingerprints. It refuses a different Cargo lock
as long as these supplements have not been reread and updated.

The two scripts `app-dist.sh` and `cli-dist.sh` call
[`scripts/licenses-dist.sh`](../scripts/licenses-dist.sh) after assembly.
The tools must be installed before running them. The generation may
consult the upstream sources to retrieve a text missing from the Cargo package.
Each distribution contains:

- `LICENSE` for StokesForge;
- `THIRD-PARTY-LICENSES.txt`, texts of the transitive Rust dependencies,
  notably Typst (Apache-2.0), with their names and versions;
- `licenses/fonts/<famille>/OFL.txt` and `licenses/phosphor/LICENSE`;
- `licenses/epaint-default-fonts/`, copyrights and permissions of the egui
  fonts, including MIT and Bitstream Vera for Hack;
- `licenses/winit/` and `licenses/smithay-clipboard/`, notices of the patches;
- `licenses/liborigin/NOTICE`, the copyright lines of the ported Origin reader
  (see "Ported source code" below);
- `licenses/uv/`, only when the package carries the `uv` binary (`uv` or
  `uv.exe` next to the application): `THIRD-PARTY-LICENSES.txt` (the crates
  statically linked into uv), `LICENSE-MIT`, `LICENSE-APACHE` and `SOURCES.txt`
  (where the source of uv and of its four MPL-2.0 crates is: the tag tarball
  with its sha256, and each crate's upstream and crates.io page; MPL-2.0 asks
  it of whoever distributes the binary) (#641);
- `licenses/python/`, `licenses/numpy/`, `licenses/scipy/`, only when the package
  carries `python-dist/` (the base set, below): the CPython `LICENSE.txt` read
  from the shipped archive and the notices of the native libraries of
  python-build-standalone (`vendor/uv/python-licenses-{linux,windows}/`, from the
  `python/licenses/` of the full archive of the pinned release; see its
  `README.md`), all the texts of the numpy wheel's `.dist-info/licenses`, and the
  scipy wheel's `LICENSE.txt` (native OpenBLAS, libgfortran, libquadmath…)
  (`scripts/licenses-python-dist.sh`, refused when the Python lock moved).

### uv notices (#641)

uv is MIT OR Apache-2.0, but its binary links about 500 crates whose notices
must travel with it. They are committed in
[`vendor/uv/licenses-linux/`](../vendor/uv/licenses-linux/) and
`licenses-windows/` (the crate set differs by target), generated by
[`scripts/uv-licenses.sh`](../scripts/uv-licenses.sh) from the GitHub source
tarball of the pinned tag (sha256 `UV_SOURCE_SHA256` in `vendor/uv/lock.env`),
with the pinned cargo-about, the policy [`scripts/uv-about.toml`](../scripts/uv-about.toml)
and the template `scripts/uv-licenses.hbs`. The policy accepts MPL-2.0
(`priority-queue`, `astral-pubgrub`, `astral-version-ranges`, `option-ext`),
CC0-1.0 (`tiny-keccak`) and CDLA-Permissive-2.0 (`webpki-root-certs`): they
are outside `deny.toml`, which does not see uv's Cargo graph, and apply to uv's
binary only. `versions.env` records the uv version, source hash and triple the
notices belong to; [`scripts/licenses-uv.sh`](../scripts/licenses-uv.sh)
(called by `licenses-dist.sh`) refuses a package whose notices differ from the
lock.

At every uv pin change: update `UV_VERSION`, the archive sha256 values and
`UV_SOURCE_SHA256` in `vendor/uv/lock.env`, run `scripts/uv-licenses.sh`
(needs network), review the licenses of the new crates against
`scripts/uv-about.toml`, commit the result.

**What ships (#639, #641).** The program links no Python. Each package carries
next to the program `uv` and `python-dist/`: the python-build-standalone
`install_only_stripped` archive of CPython (PSF license), and the numpy (BSD-3
and its bundled components) and scipy (BSD-3 and its bundled components, OpenBLAS,
libgfortran…) wheels, unmodified, so the default case works offline. A package
built without them (a development build) downloads the same files at first use.
The wheels and the archive are redistributed as upstream published them, with
their license texts delivered as listed above; the corresponding sources are the
upstream ones (CPython and python-build-standalone on GitHub, numpy and scipy on
PyPI and GitHub, at the versions pinned in `vendor/uv/lock.env`).

**Windows runtime (#641).** The executables are built with the C runtime
linked statically, so no Visual C++ redistributable is shipped: uv.exe is built
that way upstream, the Python archive carries its own `vcruntime140*.dll` and
the numpy wheel its `msvcp140`, under their own terms.

A delivery must also
provide the corresponding sources according to the applicable licenses; the
notices file is not a source archive.

## Ported source code: liborigin (#490)

The reader of Origin `.opj` files (`crates/stokesforge-import/src/origin/`) is
a Rust port of a subset of liborigin 3.0.3 (C++, Stefan Gerlach, Miquel
Garriga, Alex Kargovsky, Ion Vasilief, Knut Franke), from
`OriginAnyParser.cpp` (GPL-3.0-or-later) and `OriginParser.cpp`
(GPL-2.0-or-later, used under its "or later" clause). The port is
GPL-3.0-or-later, like the rest of the code. This is not a Cargo dependency,
so `Cargo.lock`, `deny.toml` and `vendor/crate-license-notices/` do not see
it: its copyright lines are kept in the header of each ported file and in
[`vendor/liborigin/NOTICE`](../vendor/liborigin/NOTICE), which
`scripts/licenses-dist.sh` copies to `licenses/liborigin/`. No liborigin file
is shipped.

## Origin `.opju` reader (#492)

The reader of Origin `.opju` files (`CPYUA` container, Origin 2018 and later:
`opju.rs`, `opju_cells.rs`, `opju_codec.rs` beside the `.opj` reader) is
original work: the container grammar was reverse-engineered on real files and
is documented in the module docs. It ports nothing from liborigin, so those
files carry no liborigin copyright lines. Two outside sources are involved:

- **FPC**, the floating-point compression of the cell values, is a published
  algorithm (M. Burtscher and P. Ratanaworabhan, "FPC: A High-Speed Compressor
  for Double-Precision Floating-Point Data", IEEE Transactions on Computers,
  2009). The decoder is written from the paper's description.
- The **FPC parameters** (two 4096-entry tables, the hashes), the **segment
  grammar** of the cell block and the **value tags** were first documented by
  the Apache-2.0 project quantized
  (<https://github.com/pquarterman17/quantized>, (c) 2026 Paige Quarterman,
  `docs/origin_project_format.md` section 3.3). Only those facts were used:
  none of its code or text is copied, so no Apache-2.0 `NOTICE` is shipped.
  The credit is kept in the header of each `.opju` file.

## Contributions

See [`CONTRIBUTING.md`](../CONTRIBUTING.md): every external contribution
must be proposed under GPL-3.0-or-later and carry the `Signed-off-by` of the
[DCO 1.1](../DCO). Authors keep their rights. The DCO does not give the
right to grant an additional permission or to relicense: that would require
a license CLA or the contributor's agreement. Decide this **before** the first
merged external contribution (#361).
