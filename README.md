# StokesForge

Analysis and plotting of scientific data, on Linux and Windows: workbooks,
publication figures, curve fitting and Python scripting, in the spirit of
OriginLab. Free software (GPL-3.0-or-later), written in Rust.

**[Download](https://gitlab.com/askrzypczak/stokesforge/-/releases)** ·
**[User manual](https://askrzypczak.gitlab.io/stokesforge/)** ·
**[Report a problem](https://gitlab.com/askrzypczak/stokesforge/-/issues)**

![The StokesForge main window: Project Manager, a workbook, a graph and the Object Manager](manual/src/images/interface-main-window.png)

## What it does

- **Import** instrument files (CSV, TXT and other text exports) with a live
  preview, and read the workbooks of Origin projects (`.opj`, `.opju`)
  ([manual](https://askrzypczak.gitlab.io/stokesforge/guide/import.html)).
- **Plot** with several layers and axes, then export to SVG, PDF or PNG, or
  copy the graph into another document
  ([graphs](https://askrzypczak.gitlab.io/stokesforge/guide/graphs.html), [export](https://askrzypczak.gitlab.io/stokesforge/guide/export.html)).
- **Analyse**: curve fitting, peak decomposition, deconvolution, baseline,
  integration ([manual](https://askrzypczak.gitlab.io/stokesforge/guide/analysis.html)).
- **Script** in Python with `pyst`, numpy and scipy included, and add your own
  tools as extensions ([console](https://askrzypczak.gitlab.io/stokesforge/scripting/console.html),
  [extensions](manual/src/guide/extensions.md)).

### Peak decomposition

![The analysis window splitting a spectrum into two Gaussian peaks, with residuals and results](manual/src/images/analysis-peaks.png)

### Import

![The import window recognising a JASCO spectrum and showing what each header line becomes](manual/src/images/import-overview.png)

## Getting started

[Installation](https://askrzypczak.gitlab.io/stokesforge/getting-started/installation.html), then
[your first project](https://askrzypczak.gitlab.io/stokesforge/getting-started/first-project.html). The first
start opens a demonstration project.

## For developers

The reference repository is on
[GitLab](https://gitlab.com/askrzypczak/stokesforge); the GitHub repository is
a read-only mirror, used for CI.

- **`crates/`**: the Cargo workspace, from the data model to the window. The
  role of each crate is in [`docs/architecture.md`](docs/architecture.md).
- **`docs/`**: the code documentation, starting at
  [`docs/README.md`](docs/README.md).
- **`manual/`**: the sources of the user manual (mdBook).

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

`rust-toolchain.toml` pins the toolchain. There is no optional feature and no
Python in the application process: scripts run in a separate Python prepared
by uv.

## License and contributions

Copyright © 2026 Aliocha Skrzypczak. This branch is under
**[GPL-3.0-or-later](LICENSE)**, with no additional permission.

The logo in `assets/logo/` is under the same license (see
[`assets/logo/LICENSE`](assets/logo/LICENSE)).

**Use not covered by the GPL** (for example a proprietary connector for an
instrument): an additional permission or a separate license can be requested
from the author, who considers it case by case and grants it, if at all, in
writing. None is granted by default. The third-party notices are described in
[`docs/license-and-extensions.md`](docs/license-and-extensions.md).

The distributions ship `LICENSE`,
`THIRD-PARTY-LICENSES.txt` and a `licenses/` folder (fonts, icons, patches,
CPython, numpy and scipy). The tools that check and generate the notices
must be installed before running the distribution scripts; see
the license page. The `licenses` CI job checks the policy and generates
the notices.

External contributions follow [`CONTRIBUTING.md`](CONTRIBUTING.md)
and the [DCO 1.1](DCO) (no CLA; see #361). This license applies to `main`;
the old Python/Qt implementation (`legacy-python` tag) keeps its own status.
Version 1.0.0 carried an extension exception for `pyst`; it was not
kept after 1.0.0.
