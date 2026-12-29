# EKGF ontology family

## Published repository showcase

The published gallery uses [`showcase.ttl`](showcase.ttl), which selects
`https://github.com/EKGF/ekg-ontologies.git` with `ga:gitRepository`. It builds a
clone of that repository like `grapharch build` does, with the settings in the
repository's own `.grapharch/`. It does not read the copied `sources/` corpus, and
no upstream files are copied into GraphArch.

The gallery shows the newest commit of `ga:gitRef`, the default branch. When that
cannot be built, it shows `ga:gitCommit`, and the quality issues say so. Changes of
GraphArch are verified with `ga:gitCommit` only. The commit, the repository URL, the
authors and the committers are recorded in the downloadable documentation KG.

The local `project.ttl` belongs to the older offline acceptance fixture below;
it is not the live gallery's publication configuration.

## Separate offline acceptance corpus

The checked-in CC0 `sources/` directory captures the `EKGF/ekg-ontologies`
working tree after its October 2026 documentation pass, based on commit
`ce7b810990a806333d698e2934c38c8a1384b2ec`. `showcase.ttl` records, as `ga:copiedSource` entries, the original
uncommitted state and SHA-256 digests. It contains 24 ontologies and 704 named
resources with English labels and definitions; DPROD and GraphArch are separate
projects.

This corpus supports deterministic offline acceptance tests. The gallery test
explicitly builds a local bare repository from it and injects that repository
into its test configuration. Repository tests cover refreshed default branches,
immutable commits, cache reuse and hard failures without a corpus fallback.
Rendering is also checked after deleting sources and restoring the exported KG.
