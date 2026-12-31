---
title: Publication pipeline
layout: default
parent: Usage
nav_order: 2
grapharch:
  subject: urn:grapharch:docs:topic:usage:publication-pipeline
permalink: /usage/publication-pipeline/
---

# Publication pipeline

Every GraphArch build runs the same stages over one documentation graph:

| Stage | What it does |
| --- | --- |
| Collect | Reads each source and stores what it states, with where that came from |
| Reason | Derives [class generalizations](reasoning.md) from the collected statements. When everything is assembled, a [full run](reasoning.md#the-full-run) derives the rest and checks the RDF sources |
| Document | Generates descriptions, diagrams and tables for the things in the graph |
| Assemble | Checks the project's definitions and pins one revision of its content |
| Plan | Selects and arranges the fragments of each publication target |
| Render | Writes the HTML, PDF or RDF files of each target |

[`grapharch build`](getting-started.md) runs all of them. A repository without
configuration gets defaults for everything; publication definitions in the
repository, such as `.grapharch/grapharch.ttl`, change what is published. To
look at the result of the stages, [query the graph of a
build](inspect-the-graph.md).

This page describes the rules of the stages. See
[implementation status](../other/status.md) and
[the delivery contract](../other/architecture/deliverables.md) for what is
complete.

## Definitions

Definitions may use only terms of the GraphArch namespace
(`https://ekgf.org/ontology/grapharch#`) that this GraphArch release declares
in its ontology and catalogues. An undeclared predicate, class or individual is
rejected with the term, the source file and the GraphArch version: the
definitions either need a newer GraphArch release or contain a mistake. Mentions
of such IRIs in collected content are not checked.

In a project that declares its own targets, a setting must also be on the right
resource. `ga:theme`, for example, is a setting of a profile, and
`ga:footerText` is one of a target. The build stops when the project, a target
or a profile has a setting that GraphArch doesn't read there. It names every such
setting, with its file and the place where it belongs. The `rdfs:domain` of a
property in the GraphArch ontology says which resources it is for.

## Collect

A separate collector reads each kind of source; see
[the collectors](../collectors/README.md). Project, collector identity and source
identity together determine which contribution a source owns.

- Markdown supports an optional title and one normalized subject hint:

  ```markdown
  ---
  title: Introduction
  grapharch:
    subject: urn:domain:ontology
  ---
  # Introduction

  Authored documentation.
  ```

  Other frontmatter fields are left uninterpreted. Unsupported keys inside the
  `grapharch` mapping fail explicitly. MDX components are
  [never executed](../collectors/markdown-files.md#mdx-pages).
- SPARQL files support `# grapharch:subject urn:domain:subject`. Statements are
  stored as documentable content and are never executed by the collector.
- RDF input uses its file extension to select a supported parser. Named graphs
  are preserved through contribution mappings. Blank nodes are deterministically
  skolemized by project, collector, source, source revision, and encounter order;
  this guarantees identical source bytes recollect identically, not graph
  canonicalization across differently serialized RDF.
- Tabular collection uses Triplify to read the first record of a CSV or TSV
  file as a header. It preserves the header columns, source description, and
  whole-file checksum in a source-specific named graph without retaining rows or
  cell values. The header may occupy up to 1 MiB.

Authored files are capped at 256 KiB, RDF files at 8 MiB. A larger RDF content
file is skipped with an `rdf-file-too-large` quality issue; see
[Large RDF files](build-policy.md#large-rdf-files). Each producer buffers
at most 256 quads and 1 MiB of accounted chunk data. The writer separately bounds
queued messages and bytes, including metadata. These are initial explicit limits,
not measured performance claims. Every attempt is registered before source I/O;
parse or read failures preserve the previous contribution and block readiness
checks until the source is successfully recollected or explicitly removed.

## Assemble

Assembly selects only the requested project's collected and documented
contributions. Plans are excluded, so resolving targets does not change the next
source revision. Schema validation reads the pinned logical data, not inactive or
staging graphs. A guarded promotion rechecks pending and failed inputs and current
contribution heads; an invalid edit cannot replace the last validated revision.

## Plan

Placement rules are explicit: profile placement orders must be distinct
nonnegative `xsd:integer` literals; multiple selected fragments in one component require
explicit distinct fragment orders. A single selected fragment needs no extra
order hint. Fragment subjects must fall within the resolved scope. Required
references must resolve to selected profile content within that scope or to an
explicit `ExternalReference`. A plain Markdown or SPARQL file without a subject hint
documents its stable source artifact identity.

Destination directories must be relative, without traversal or dot
components. Equal or nested target destinations fail.

A plan stays readable after another run replaces the plan of its target.

## Render

Rendering reads the immutable plan and validated source revision from the graph;
it does not reopen original source files. HTML targets produce `index.html` and
`style.css`; Typst targets produce `main.typ` and `document.pdf`. Each target
includes `manifest.yaml` recording its inputs and generated files. Embedded fonts
and the Rust Typst compiler require no system Typst installation or network.

Profiles select named themes with IRIs, such as `ga:theme ga:SpecificationTheme`
or `ga:theme ga:ReaderTheme` for single-document HTML. Components use
`ga:sectionKind "section"`, `"appendix"`, `"glossary"`, or `"references"`.
Titles use `dcterms:title`. Markdown heading levels are relative to each fragment's
shallowest heading level; a skipped heading level is a quality issue. Internal
subject links resolve to stable publication anchors. External references may
supply `ga:url`.

The renderer caps each fragment at 1 MiB, each target at 10,000 entries and 16 MiB
of body text, and tables at 32 columns. These are resource bounds, not performance
acceptance measurements.

Output is staged privately before directory promotion. Native file locks serialize
filesystem promotion and release on process exit. Interrupted directory promotion
is recovered on the next request. Existing unowned directories and extra files fail
ownership checks and are preserved. Publication jobs and their outcomes are
recorded in `urn:grapharch:publications` without changing source contribution heads.

For standards-style publication front matter and numbered navigation, use the
[specification renderer](specification-renderer.md) with `ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>`.

## Library interfaces

The stages are separate in the Rust library:

- `Collector::produce` streams normalized assertions into `ContributionStream`;
  the shared `collect` lifecycle registers, finalizes, or aborts the attempt.
- `collect_all` schedules a lazy collector iterator with bounded concurrency. A
  source that fails is left out with a `collection-failed` quality issue, and
  the other sources are collected; only a source whose `Collector::role` is
  `Definition`, such as publication definitions, ends the build.
- `GraphWriter` owns the embedded backend's serial write queue; `write` splits
  output on both byte and quad counts, while `push` accepts already bounded chunks.
- `Dataset` supports memory/disk storage, source attempts, immutable snapshots,
  streaming inspection SELECT results, and dataset export and import. An import
  needs an empty dataset. An export includes ownership metadata, retained
  versions, and snapshots, so a publication can be rendered again without its
  sources.
- `Dataset::logical_pattern` scopes triple patterns to a pinned snapshot so
  inactive and staging data cannot enter publication queries.
- `Dataset::reason_subclasses` derives [class generalizations](reasoning.md) of
  one graph.
- `Assembler` validates a project revision and records a guarded current pointer.
- `TargetPlanner` records target-specific entries, validates references and output
  directory separation, and returns an immutable plan snapshot.
- `Publisher` renders a pinned plan with bounded workers and guarded artifact promotion.
  Its clones share the workers. Requests carry monotonic sequence numbers;
  superseded work cannot replace a newer request.
- `ScopeResolver` uses graph-backed working sets for membership and traversal.
  Composition cycles fail; domain relationship cycles terminate through visited
  membership. Composition nesting has an explicit 64-level limit.
- Specialized OWL/SHACL documentor types generate descriptions and assertion
  fragments. The OWL-class path has behavioral coverage, including removal of
  obsolete generated fragments while preserving historical snapshots. The other
  documentor types and complete SHACL interpretation need additional acceptance
  coverage.

The [showcase catalog](examples.md) runs these stages for its examples.

### Execution policy and diagnostic fragments

The [build policy](build-policy.md) is lenient by default: content and source
errors become quality issues and the output is published. `--strict[=SEVERITY]`
and `--fail-fast` are global and mutually exclusive. A collector that cannot
produce its source at all still fails and blocks assembly of a clean revision.

Collection and publication failures are retained as SHACL
`sh:ValidationResult`s, with severity, kind, message and focus node, plus the
affected fragment when known, operation provenance and a pinned input revision.
Each result has its own `ga:Fragment` containing Markdown, linked through
`ga:fragment`. Collection errors live in `urn:grapharch:diagnostics`. A
publication job lives in `urn:grapharch:publications` and generates one
`sh:ValidationReport` in its own graph, `urn:grapharch:quality:<job>`, which
holds the job's results and their fragments. These derived graphs do not advance source
contribution heads or change the source revision being diagnosed.

The specification renderer includes an errors addendum in HTML and PDF when
rendering encounters unresolved references. Its manifest records the issues and
the build policy; the job becomes `published-with-errors`. A `--strict` build
exits unsuccessfully after producing the preview. Fatal parsing, storage, or
compilation failures remain hard errors.

The dedicated specification renderer produces `index.html`, `style.css`,
`main.typ`, and `document.pdf` from the same pinned plan. The HTML PDF icon links
to that PDF. Publication stages and promotes the paired artifacts together.

## Exact-revision builds

An exact-revision build takes its content from one exact commit and its GraphArch
definitions from another, the controlling commit. The published branch then needs
no GraphArch configuration, and none of its code runs. GraphArch builds this way:

- the [versions](chapters.md#versions) of a specification that a website
  publishes from branches, tags, commits and pull requests, when the project names
  its collectors;
- a gallery showcase that names two exact commits.

The definitions file must be committed, and the working file must be identical to
the committed one. GraphArch reads both the definitions and the content from Git's
objects, never from the working tree.

Where the output is deployed is an input of the build, never source content. Each
target's `ga:thisVersion`, or the address of a website, is derived from the address
of the publication and the target's `ga:destination`: the destination directory,
with a trailing `/`, for HTML renderers, and the PDF file for a Typst target. A
version of a specification that states its own `ga:thisVersion` beneath the address
of the website is [published there](chapters.md#versions) instead. Other version
links, such as `ga:latestVersion` and `ga:editorDraft`, remain authored metadata,
and authored links between targets of one build stay relative to the page.

The definitions name every collector use with `ga:collector`, each reading
one `ga:sourcePath` of the content tree; the content cannot add collectors.
A content contribution that asserts publication definition vocabulary, such
as `ga:target`, `ga:placement`, `ga:renderer` or a `ga:Target`, or that
describes a resource the definitions declare, is rejected: only the
controlling definitions define publications. `ga:includedIn` places the
subjects of a collector use's `ga:fragment` in a scope. It is required on
every collector use that names a `ga:fragment`, including Markdown files and
pages, code examples and legal preambles: a fragment outside every scope would
be collected and never published, so a missing inclusion fails the build. A
`ga:VocabularyReferenceDocumentor` use generates term fragments into the
components of its authored `ga:ReferenceSection` resources; placements are
authored in each profile. `ga:metadataSource` and `ga:derivedMetadata` derive
header values from the native source's own contribution:

```turtle
doc:specification ga:metadataSource doc:source:ontology ;
    ga:derivedMetadata dct:title, dct:description, ga:license, ga:publicationDate .
```

The mapping is fixed: `dct:title` and `dct:description` from the same
predicates, `ga:license` from `dct:license`, and `ga:publicationDate` from
`dct:issued`. A missing or multi-valued native value is an error, and so is an
explicit definition value for a derived predicate. A source without an
issuance date instead declares an explicit `ga:publicationDate` on its targets
and does not derive it; this describes the publication without adding an
issuance assertion to the source ontology.

## Reasoning

Every build runs the Reason stage. See [Reasoning](reasoning.md) for its
exact two-rule profile, graph selection and finite budgets.
