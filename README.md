# GraphArch

[![Docs CI](https://github.com/EKGF/grapharch/actions/workflows/pages.yml/badge.svg?branch=main)](https://github.com/EKGF/grapharch/actions/workflows/pages.yml)
[![Build](https://github.com/EKGF/grapharch/actions/workflows/rust-ci.yml/badge.svg?branch=main)](https://github.com/EKGF/grapharch/actions/workflows/rust-ci.yml)
[![GraphArch](https://img.shields.io/badge/GraphArch-2563eb)](https://ekgf.github.io/grapharch/)
[![GitHub Marketplace](https://img.shields.io/badge/Marketplace-grapharch--ghpages-2563eb?logo=github)](https://github.com/marketplace/actions/grapharch-ghpages)
[![License](https://img.shields.io/github/license/EKGF/grapharch)](https://github.com/EKGF/grapharch/blob/main/LICENSE)

Turn authored text, ontologies, shapes, and related RDF into a documentation
knowledge graph, then publish a specification, companion website, or PDF.
GraphArch is one command-line tool and one GitHub Action: use the same command
locally and in CI.

## Topics

| Topic | Guide |
|---|---|
| Install GraphArch and build your first publication | [Getting started](https://ekgf.github.io/grapharch/usage/getting-started/) |
| Build and publish documentation with the GitHub Action | [GitHub Actions](https://ekgf.github.io/grapharch/usage/github-actions/) |
| Build and publish to GitHub Pages in one step | [EKGF/grapharch-ghpages](https://github.com/EKGF/grapharch-ghpages) |
| Publish an ontology family | [Ontology families](https://ekgf.github.io/grapharch/usage/ontology-families/) |
| Publish a specification, companion website, and PDF | [Publication families](https://ekgf.github.io/grapharch/usage/publication-families/) |
| Generate a documentation website | [Self-hosted documentation](https://ekgf.github.io/grapharch/usage/self-hosting/) |
| Render OWL class diagrams (Java and PlantUML) | [OWL class diagrams](https://ekgf.github.io/grapharch/features/owl-class-diagrams/) |
| See generated HTML, PDFs, and documentation graphs | [Showcase gallery](https://ekgf.github.io/grapharch/showcases/) |
| Run the executable showcases | [Examples](https://ekgf.github.io/grapharch/usage/examples/) |
| Switch from LODE | [Migrate from LODE](https://ekgf.github.io/grapharch/usage/migrate-from-lode/) |
| Every usage guide | [Usage](https://ekgf.github.io/grapharch/usage/) |
| Build from source and contribute | [Contributing](https://github.com/EKGF/grapharch/blob/main/CONTRIBUTING.md) and [Rust development](https://ekgf.github.io/grapharch/other/contribute/rust/) |
| Current limits | [Implementation status](https://ekgf.github.io/grapharch/status) |

## Source layout

GraphArch is one Cargo workspace. The root package is the `grapharch`
command-line tool; `crates/` holds one library crate per pipeline stage,
support crate and suite, such as `grapharch-core`,
`grapharch-collectors-markdown` and `grapharch-renderers-website`. All crates
share one version and are released together; install the tool with
`cargo install grapharch --locked`. The
[code layout](https://ekgf.github.io/grapharch/other/architecture/#code-layout)
lists every crate and the dependencies allowed between them.

## License

GraphArch is available under the
[MIT license](https://github.com/EKGF/grapharch/blob/main/LICENSE). Bundled
reference sources and fonts retain their own licenses.
