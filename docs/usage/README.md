---
title: Usage
layout: default
nav_order: 1
grapharch:
  subject: urn:grapharch:docs:topic:usage
permalink: /usage/
---

# Using Grapharch

GraphArch is one command-line tool for collecting documentation sources and
publishing websites, specifications, and PDFs. Keep the configuration in your
project and use the same publication command locally and in CI.

Begin with [Getting started](getting-started.md), then run one of these workflows:

| Task | Guide |
|---|---|
| Preview a website while you write | [Local preview](local-preview.md) |
| Brand and link a zero-configuration site | [Refine a zero-configuration site](site-overlays.md) |
| Adjust colours, logo, fonts and footer of the standard theme | [Customising the standard theme](standard-theme.md) |
| Understand the Documentation, Code, Data and Repository tabs | [Chapters](chapters.md) |
| Publish an OWL ontology or SKOS vocabulary previously documented with LODE | [Migrate from LODE](migrate-from-lode.md) |
| Import a MkDocs repository without Python | [Import MkDocs sites](mkdocs.md) |
| Import an mdBook without running mdBook | [Import mdBook books](mdbook.md) |
| Ask the documentation graph a question, or give it to an AI assistant | [Inspect the documentation graph](inspect-the-graph.md) |
| Collect sources and publish from a pinned KG | [Publication pipeline](publication-pipeline.md) |
| Generate this documentation website | [Self-hosted documentation](self-hosting.md) |
| Publish a standards-style specification and PDF | [Specification renderer](specification-renderer.md) |
| Generate navigable OWL class neighborhoods | [OWL class diagrams](../features/owl-class-diagrams.md) |
| Document separately declared class validation shapes | [SHACL views of classes](shacl-class-views.md) |
| Build an ontology family in CI or publish it to Pages | [GitHub Actions](github-actions.md) |

## Defaults and overrides

`grapharch build` needs no GraphArch configuration. It infers a complete
publication from the repository and records those defaults as RDF in the
documentation graph. Override them with RDF, such as a
[site overlay](site-overlays.md), or with hints in the frontmatter of a page.
`grapharch serve` previews the same website.

A repository that declares a `ga:Project` publishes its declared targets instead
of the inferred website. `build` and `serve` publish all of them into one output;
`--target` selects one. See
[Build every target](publication-families.md#build-every-target).

The `grapharch publication` commands build one target from another place, such as
a remote repository or an exact commit, and run single stages (collect, assemble,
plan, render) against a retained knowledge graph.

See
[Getting started](getting-started.md) for prebuilt installation options, current
release availability, and the contributor-only source-build path.

For the kinds of things GraphArch currently recognises, browse
[Documentable Things](../documentable-things/README.md). That catalogue is
separate from the source, CI, and publishing workflows collected here.
