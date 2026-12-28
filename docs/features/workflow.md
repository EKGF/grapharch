---
title: Local builds and CI
parent: Features
nav_order: 6
permalink: /features/workflow/
grapharch:
  subject: urn:grapharch:docs:topic:features:workflow
---

# Use the same publication workflow locally and in CI

Install the CLI, keep publication definitions with your project, and build into
a dedicated output directory. After editing source content or hints, run the
same command again. The generated site is ready for a static host such as
GitHub Pages.

## Choose a build path

| Project | Start with |
| --- | --- |
| A repository of related ontologies | [Ontology-family builds](../usage/ontology-families.md) |
| A tree of authored documentation | [Website builds](../usage/self-hosting.md) |
| Several independently arranged publications | [Publication targets](../usage/publication-families.md) |
| Rust code that collects, plans or renders by itself | [Library interfaces](../usage/publication-pipeline.md#library-interfaces) |

Use [Getting started](../usage/getting-started.md) for prebuilt installation
options and the [GitHub Actions guide](../usage/github-actions.md) for CI setup.
Pin a released GraphArch version in automation so a rebuild uses the intended
generator version.

## Rebuild without losing a good publication

Independent sources are collected concurrently. Persistent family builds can
reuse unchanged contributions, and bookshelf publications can reuse unchanged
book PDFs after checking their inputs and checksums. The Git cache avoids a
fresh clone on every remote build.

Generated files belong to their target. GraphArch stages a complete generation
before promoting it. Failed or superseded work does not replace the previous
complete publication, and files that GraphArch does not own are preserved.

## Keep failure policy explicit

A content or source error becomes a quality issue: the build publishes with a
fallback and reports it. `--strict` fails the build after publishing when issues
remain, and `--fail-fast` stops at the first one; see the
[build policy](../usage/build-policy.md). A preview with issues is not an
approved standard. Issues remain visible in the output, manifest and KG.

Rebuild time depends on source size, queries, and PDF complexity. Large books
can take materially longer than an HTML-only reference. While writing, use
[`grapharch serve`](../usage/local-preview.md): it rebuilds the website when a
source changes and reloads the open pages. A live editor extension is not
available.
