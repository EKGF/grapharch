---
title: Publishing and verifying showcases
parent: Usage
nav_order: 17
permalink: /usage/showcase-publishing/
grapharch:
  subject: urn:grapharch:docs:topic:usage:showcase-publishing
---

# Publishing and verifying showcases

The gallery previews display the actual generated HTML. All publication artifacts
are retained in the KG and can be rendered again after their source files are
removed. The examples also serve as regression and live integration tests.

Every declared showcase is attempted, even when another case fails. Unexpected
failures block a new publication. Verification retains a structured per-case
report, KG diagnostics, and collected case graphs where available; declared
expected-error examples are checked against their expected diagnostics.

See [Examples and showcases](examples.md) for runnable commands, fixture
coverage, and the limits of each demonstration.

## Showcases that follow a repository

A repository-build showcase can follow a branch of another repository with
`ga:gitRef`. That repository changes without GraphArch, so the showcase also has
a fixed commit, `ga:gitCommit`:

- Pull requests, `main` and releases verify only the fixed commit. A failure there
  is a fault of GraphArch, and blocks.
- Publishing the documentation tries the newest commit first. When that cannot be
  built, the showcase shows the fixed commit, and the quality issues of the site get
  the warning `showcase-newest-failed` with the repository, the commit and the
  reason. The documentation is published all the same.
- The nightly documentation run also builds the newest commit on its own, and turns
  red when that fails. It blocks nothing.

The fixed commit changes only by hand, to test something newer.

## Describing a showcase

The source registry, `examples/showcases.ttl`, owns each example's title,
description, original source and credits. Repeated `ga:showcaseInput`,
`ga:showcaseCapability` and `ga:showcaseUseCase` labels describe what the example
actually demonstrates. `dct:source` links to its public source and `dct:rights`
provides concise attribution. Labels are limited to 64 bytes and 16 per category.
Available output filters come from the retained HTML, PDF and KG artifacts,
not from claims in the registry. PDF is optional: an HTML-only example still
provides its website and retained KG, without a fabricated PDF download.

Search and filters work entirely in the browser and keep their state in the URL,
including under a GitHub Pages project path. Without JavaScript, every showcase
and download remains available. Each showcase introduction retains all named PDF editions and links to the other publication outputs.
