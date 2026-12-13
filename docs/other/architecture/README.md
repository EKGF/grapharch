---
title: Architecture
layout: default
parent: Other
nav_order: 1
permalink: /architecture/
grapharch:
  subject: urn:grapharch:docs:topic:other:architecture
---
# Architecture

The [design goals](../../design-goals/README.md) describe the priorities behind
GraphArch. The delivery contract is
[the architecture and deliverables specification](deliverables.md).
It defines six publication stages sharing one RDF dataset; the
[Reason stage](../../usage/reasoning.md) runs in every build between collection
and documentation:

```mermaid
flowchart TB
    C[Collect sources] --> D[(Shared KG)]
    D -->|Reason| G[Document]
    G --> D
    D --> A[Assemble revision]
    A --> P[Resolve target plan]
    P --> R[Render HTML or PDF]
```

Subjects, authored and generated fragments, provenance, and instructions have
stable graph identities. Website navigation and PDF reading order belong to
target-specific plans, not to collected content. One ontology need not be one
book. Multiple projects and publication targets can reuse the same subjects.

Collectors stream bounded contribution chunks through bounded Tokio channels.
A backend write coordinator controls batching and writer concurrency. Completed
contributions are assembled into a validated revision before publication;
partial or superseded attempts cannot replace valid state. See the delivery
specification for backpressure, cancellation, and incremental preview contracts.

## Code layout

The code follows the stages of the
[delivery contract](deliverables.md): Collect → Reason → Document → Assemble →
Resolve publication → Render. Each stage reads and writes the shared dataset;
no stage calls another stage's components.

Today the stages are modules of one crate under `src/publication`; each future
crate is exactly one module subtree:

| Module | Future crate | Stages | Contents |
| --- | --- | --- | --- |
| `core` | `grapharch-core` | Reason | The dataset and shared writer, reasoning, vocabulary, diagnostics, publication definitions and catalogues, the Collector and Documentor contracts, the resolved plan handle, and the read models every stage shares, such as the class-diagram projection and the repository's forge, topics and resources |
| `collectors::<suite>` | `grapharch-collectors-<suite>` | Collect | Collector suites, which read sources into the dataset |
| `documentors::<suite>` | `grapharch-documentors-<suite>` | Document | Documentor suites (`ga:Documentor`), which turn collected RDF into fragments |
| `planner` | `grapharch-planner` | Assemble, Resolve publication | Assembly of a revision, and each target's scope, profile, placement and plan |
| `renderers::<suite>` | `grapharch-renderers-<suite>` | Render | Renderer suites, which write HTML, PDF and other outputs from a resolved plan |
| `app` | `grapharch` | — | The application: the CLI, builds, galleries, showcases, hosting and the MCP server |

A **suite** holds one or more components of a single kind, never mixed: a
*collector suite*, a *documentor suite* or a *renderer suite*. Its components
are variations on a theme that share most of their logic; a suite of one is
normal. Suite crates have plural names, and their display names always include
the kind, because themes recur across kinds:

| Suite | Module | Components |
| --- | --- | --- |
| Markdown Collector Suite | `collectors::markdown` | Authored Markdown and SPARQL pages, MkDocs and mdBook imports, page navigation, ADRs, abbreviations, authored use cases |
| Image Collector Suite | `collectors::image` | HTTP and local images, and the image references, variants and fragments of authored Markdown |
| RDF Collector Suite | `collectors::rdf` | RDF file, RDF URL and SPARQL endpoint collectors |
| Diagram Collector Suite | `collectors::diagram` | PlantUML and Fletcher collectors |
| Data Collector Suite | `collectors::data` | Data files, data schemas, tabular sources, APIs, Python declarations |
| Asset Collector Suite | `collectors::asset` | Text downloads and generated publication artifacts |
| Repository Collector Suite | `collectors::repository` | Repository awareness from Git, the forge and package manifests; repository publications |
| People Collector Suite | `collectors::people` | ORCID and GitHub contributors |
| W3C Specification Collector Suite | `collectors::w3c` | Published W3C specifications |
| Vocabulary Documentor Suite | `documentors::vocabulary` | Annotated terms, term tables, vocabulary references, SKOS, SHACL queries, OWL and SHACL resource documentors |
| Pages Documentor Suite | `documentors::pages` | Code, Data, dataset, schema, specification and chapter pages |
| Diagram Documentor Suite | `documentors::diagram` | Fletcher, PlantUML and Mermaid fragments |
| Maturity Documentor Suite | `documentors::maturity` | Maturity models and their overview |
| Metadata Documentor Suite | `documentors::metadata` | Native header metadata, scope inclusion of collector uses |
| Publication Inventory Documentor Suite | `documentors::inventory` | The publication inventory |
| Use Case Documentor Suite | `documentors::use_cases` | Use cases |
| Bookshelf Renderer Suite | `renderers::bookshelf` | Module books and the native book workers that compile them |

Modules shared by the suites of one kind are not suites and have singular
names: `collectors::support` (`grapharch-collector-support`),
`collectors::scanner` (`grapharch-collector-scanner`: Git discovery and
provenance, configured Git dependencies, umbrella sources, source checkouts and
the HTML preamble read from a pinned blob), `documentors::support`
(`grapharch-documentor-support`) and `renderers::engine`
(`grapharch-render-engine`). The render engine still holds the Website,
Specification, HTML, Typst, RDF and OWL class diagram writers: they share the
plan model, markup and the website's link catalogue in mutual dependencies, so
they become separate suites only once those cycles are broken.

Each stage has one registration point that maps a component kind to its suite:
`collectors::registry` builds every configured collector from its
`CollectorKind`, and `renderers::registry` (the `Publisher`) maps each
`Renderer` to a `RendererSuite` and hands it the plan. Adding a component means
adding its module to a suite and one registry line. The kind enums
(`CollectorKind`, `DocumentorKind`, `Renderer`) live in `core`.

Dependencies point one way: `core` ← suites, support modules and the planner ←
`app`. `core` imports no stage; the planner imports only `core`; a suite
imports only `core`, its kind's support module and the suites
`tests/stage_boundaries.rs` allows (the collector registry imports every
collector suite, the scanner imports the Markdown, Image and RDF collector
suites, the Markdown suite imports the Image suite, and the renderer registry
imports the Bookshelf suite). That test enforces the fence; test-only code may
use another stage's components as fixtures.

ReSpec is a named migration reference; see the [feature compatibility map and
exact-output acceptance contract](respec-compatibility.md). Authority identity is
a graph concern, independent of renderer implementation.

## Website chapters

GraphArch discovers built-in chapters from repository content. The website
profile in `grapharch.ttl` can add custom chapters and suppress automatic
chapters where supported. See [chapter configuration](../../usage/chapters.md).

| Chapter | Content and placement |
| --- | --- |
| Documentation | General documentation in Markdown and other supported formats. Pages that belong to another automatic chapter are excluded from Documentation. |
| Code | Source code and the references GraphArch derives from it. |
| Data | Datasets, schemas, ontologies, taxonomies, shapes, and models. |
| Spec | Specification sites generated for OWL ontologies at `/spec/<ontology-slug>/`, with a distinct site for each ontology in a multi-ontology publication. |
| Repository | Facts about the repository itself, including releases, packages and downloads, licensing and copyright, and contributing. |

Each enabled chapter with content appears in the primary navigation, including
on the project homepage. The Repository tab opens `/repository/`, where its
topics are available through the chapter landing page and sidebar. The site
footer does not list those topics.

Build 833 of the GraphArch site exposed a rendering defect. The homepage
header suppresses the Repository tab, and the shared page shell inserts the
chapter's topic links above the EKGF footer. The correction is to render
Repository through the same chapter navigation as the other built-ins and
remove the separate topic strip. Verify that the homepage displays the tab
when Repository is enabled and has content, that the tab opens the chapter
with its topic links, and that omitting Repository removes the tab and pages.

### Ontology specifications

Each ontology has one canonical specification site at `/spec/<ontology-slug>/`.
Use GraphArch's existing standalone specification layout, following the
publication conventions familiar from ReSpec and LODE. The
[DPROD specification](https://ekgf.github.io/dprod/spec/develop/specification/)
is the GraphArch reference for that presentation.

Data lists each ontology with a link or card pointing to its canonical
specification. The canonical route serves the standalone specification with
its own document navigation. The Data chapter does not embed a second
presentation of the specification in the repository website shell.

The **Spec** tab follows **Data** and precedes **Repository**. With one
specification, the tab opens that specification directly. With multiple
specifications, it opens `/spec/`, a family page with one card per ontology
linking to its specification. With no specifications, the tab is omitted.

The current Store Facade website shows the defect this design addresses.
The website renderer reads `ga:specificationRoute` from the Data ontology
page and wraps the retained specification body in the Data layout at the
specification URL. Verify the corrected design with zero, one, and multiple
ontologies, including that Data cards and the Spec navigation link to the
same standalone documents.

## Existing implementation and replacement boundaries

The existing Rust source, loader, documentor, and Typst code is the starting
point. Its separate loader/model stores, random book/chapter identities,
example.org vocabulary, and source-to-book mapping are prototype behavior, not
the new publication contract. Markdown processing and HTML generation remain
incomplete in that prototype. New graph-backed publication definitions live in
`src/publication`; implementation status is recorded on the [status page](../status.md).

Embedded Oxigraph and external RDF4J transactions implement the same stage
interfaces. External KG connections must demonstrate SERIALIZABLE isolation
using a predicate-range/phantom conflict probe; standard SPARQL Query/Update
endpoints alone are rejected as writable KG backends. Generic endpoints remain
supported collection sources through specialized CONSTRUCT/DESCRIBE collectors.
See [SPARQL endpoints](../../usage/sparql-endpoints.md) for configuration and
protocol limits. Backend support requires consistency and failure contract tests,
not merely successful query execution.

A persistent family build records a bounded ownership manifest using PROV and
Dublin Core terms. Discovery registers a pending document-stage contribution
before source I/O. A separate durable inventory records planned ownership before
collection or documentation starts. Failed or interrupted runs therefore remain
accountable when the next run retires their inputs; they cannot leave newly
promoted source contributions outside the ownership manifest. Inventory reads
use one bounded query, and successful runs trim the inventory to their final
owned set. Failed discovery blocks assembly; successful discovery retires only
missing managed contributions. Generated family bindings belong to the
document stage. Documentors pin collected-stage assertions, so a new run cannot
incorporate its own preceding generated output into its input revision. Historical
snapshots continue to reference their immutable contribution graphs. A VS Code extension is a later consumer
of the same long-lived incremental pipeline.
