# GraphArch

[![Docs CI](https://github.com/EKGF/grapharch/actions/workflows/pages.yml/badge.svg?branch=main)](https://github.com/EKGF/grapharch/actions/workflows/pages.yml)
[![Build](https://github.com/EKGF/grapharch/actions/workflows/rust-ci.yml/badge.svg?branch=main)](https://github.com/EKGF/grapharch/actions/workflows/rust-ci.yml)
[![GraphArch](https://img.shields.io/badge/GraphArch-2563eb)](https://ekgf.github.io/grapharch/)
[![GitHub Marketplace](https://img.shields.io/badge/Marketplace-Publish%20documentation%20with%20GraphArch-2563eb?logo=github)](https://github.com/marketplace/actions/publish-documentation-with-grapharch)
[![License](https://img.shields.io/github/license/EKGF/grapharch)](LICENSE)

Turn authored text, ontologies, shapes, and related RDF into a documentation
knowledge graph, then publish a specification, companion website, or PDF.

GraphArch is one command-line tool. Keep your content and publication
configuration in your project; use the same command locally and in CI.

## Get started

Install the native executable with uv:

```sh
uv tool install grapharch
```

Run once with `uvx grapharch --help`, or install in an activated Python
virtual environment with `python -m pip install grapharch`.

See [Install](https://ekgf.github.io/grapharch/usage/getting-started/) for pipx, Homebrew, standalone downloads, Cargo,
npm, supported platforms and version pinning.

To build in GitHub Actions:

```yaml
- uses: actions/checkout@v7
- uses: EKGF/grapharch/.github/actions/grapharch@latest
  with:
    source-kind: checkout
```

The moving action installs the latest published GraphArch release on every run,
verifying its checksum and source provenance. Scheduled builds refresh documentation
with new generator features even when your source repository has not changed.

The action is listed on the GitHub Marketplace as
[Publish documentation with GraphArch](https://github.com/marketplace/actions/publish-documentation-with-grapharch).
See [GitHub Actions](https://ekgf.github.io/grapharch/usage/github-actions/)
for configuration and Pages publication.

Building OWL class diagrams also requires a local Java and PlantUML installation.
The repository’s GitHub Action provisions the pinned renderer explicitly; ordinary
Markdown builds and rendering a retained graph do not need it. See
[OWL class diagrams](docs/features/owl-class-diagrams.md) for the dependency contract.

After installation:

```sh
grapharch --version
grapharch build ./ontology.ttl
# Or discover Markdown and RDF in the current directory:
grapharch build .
```

Open `output/grapharch/site/index.html`. No configuration or frontmatter is
required; GraphArch keeps the collected documentation graph alongside the site.
Add publication configuration when you need specific branding, scopes, or outputs.

Follow [Getting started](https://ekgf.github.io/grapharch/usage/getting-started/)
for installation options and your first publication. See the
[showcase gallery](https://ekgf.github.io/grapharch/showcases/) for generated
HTML, PDFs, and downloadable documentation graphs.

## Publish your documentation

GraphArch can read a directory, a local Git checkout including your edits, or a
remote Git repository. Your publication definitions select the content,
publishing authority, style, and outputs.

- [Publish an ontology family](https://ekgf.github.io/grapharch/usage/ontology-families/).
- [Publish a specification, companion website, and PDF](https://ekgf.github.io/grapharch/usage/publication-families/).
- [Generate a documentation website](https://ekgf.github.io/grapharch/usage/self-hosting/).

The same pipeline works with your own ontologies, repositories, and publishing
authority. EKGF ontologies and DPROD are examples, alongside the other
[executable showcases](docs/usage/examples.md).

## Coming from LODE

[LODE (Live OWL Documentation Environment)](https://github.com/opencitations/lode),
maintained by OpenCitations, is a reference for publishing browsable ontology
documentation. See the [LODE migration guide](docs/usage/migrate-from-lode.md)
for equivalent GraphArch commands, differences in the generated site, and the
LODE workflows that still need separate tooling.

## Build from source

This is for contributors and people testing unreleased changes. Install the
[development prerequisites](docs/other/contribute/rust-install.md), then run:

```sh
git clone https://github.com/EKGF/grapharch.git
cd grapharch
cargo build --release --locked
./target/release/grapharch --help
```

On Windows, run `target\release\grapharch.exe --help` after the build. See
[Contributing](CONTRIBUTING.md) for development guidance and the
[implementation status](docs/other/status.md) for current limits.

## License

GraphArch is available under the [MIT license](LICENSE). Bundled reference
sources and fonts retain their own licenses.
