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

A [proposed design for quality assessment](quality-assessment.md) adds a second
pass, which renders a dashboard from everything that the first pass found.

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

The stages are crates of one Cargo workspace. Each crate under `crates/` is
one stage, support crate or suite; the application is the workspace's root
package:

| Crate | Path | Stages | Contents |
| --- | --- | --- | --- |
| `grapharch-yaml` | `crates/grapharch-yaml` | — | The one YAML reader and writer, on the safe-Rust `serde-saphyr` |
| `grapharch-rdf-io` | `crates/grapharch-rdf-io` | — | How RDF and OWL are read and written: syntax detection, one streaming reader and writer over the published `rdf-*-codec` and `owl-*-codec` crates, and the translation to the dataset's terms |
| `grapharch-core` | `crates/grapharch-core` | Reason | The dataset and shared writer, reasoning, vocabulary, diagnostics, publication definitions and catalogues, the Collector and Documentor contracts, the resolved plan handle, the read models every stage shares, such as the repository's forge, topics and resources, and the assets several stages embed (the ontology, fonts and icon sets) |
| `grapharch-class-diagram` | `crates/grapharch-class-diagram` | — | The class diagram of an ontology term, as typed content: the vocabulary documentors write it, the OWL Class Diagram Renderer Suite draws it |
| `grapharch-known-vocabularies` | `crates/grapharch-known-vocabularies` | — | The registry of published vocabularies, and whether an ontology in a repository is a vendored copy of one of them or the project's own |
| `grapharch-collectors-<suite>` | `crates/grapharch-collectors-<suite>` | Collect | Collector suites, which read sources into the dataset |
| `grapharch-documentors-<suite>` | `crates/grapharch-documentors-<suite>` | Document | Documentor suites (`ga:Documentor`), which turn collected RDF into fragments |
| `grapharch-planner` | `crates/grapharch-planner` | Assemble, Resolve publication | Assembly of a revision, and each target's scope, profile, placement and plan |
| `grapharch-renderers-<suite>` | `crates/grapharch-renderers-<suite>` | Render | Renderer suites, which write HTML, PDF and other outputs from a resolved plan |
| `grapharch-preview` | `crates/grapharch-preview` | — | The preview server behind `grapharch serve`: it watches the sources, asks the application to build, exchanges the files in the output directory when a build is complete, and reloads open pages |
| `grapharch` | the repository root (`src/`) | — | The application: the CLI, builds, galleries, showcases, hosting, the MCP server and the stage registries |

A **suite** holds one or more components of a single kind, never mixed: a
*collector suite*, a *documentor suite* or a *renderer suite*. Its components
are variations on a theme that share most of their logic; a suite of one is
normal. Suite crates have plural names, and their display names always include
the kind, because themes recur across kinds:

| Suite | Crate | Components |
| --- | --- | --- |
| Markdown Collector Suite | `grapharch-collectors-markdown` | Authored Markdown and SPARQL pages, MkDocs and mdBook imports, page navigation, ADRs, abbreviations |
| Image Collector Suite | `grapharch-collectors-image` | HTTP and local images, and the image references, variants and fragments of authored Markdown |
| OWL Collector Suite | `grapharch-collectors-owl` | OWL file collector: OWL 2 Functional, Manchester, OWL/XML and OWL/JSON documents mapped to RDF |
| RDF Collector Suite | `grapharch-collectors-rdf` | RDF file, RDF URL and SPARQL endpoint collectors |
| Diagram Collector Suite | `grapharch-collectors-diagram` | PlantUML and Fletcher collectors |
| Data Collector Suite | `grapharch-collectors-data` | Data files, data schemas, tabular sources, APIs, Python declarations |
| Asset Collector Suite | `grapharch-collectors-asset` | Text downloads, generated publication artifacts and the original bytes of source files |
| Repository Collector Suite | `grapharch-collectors-repository` | Repository awareness from Git, the forge and package manifests; repository publications |
| Git Collector Suite | `grapharch-collectors-git` | Git discovery and provenance, configured Git dependencies, source checkouts, and the HTML preamble read from a pinned blob |
| People Collector Suite | `grapharch-collectors-people` | ORCID and GitHub contributors |
| Use Case Collector Suite | `grapharch-collectors-use-cases` | Use case, story, query and note files of a use case tree as one DCAT dataset; use cases authored as Markdown pages |
| W3C Specification Collector Suite | `grapharch-collectors-w3c` | Published W3C specifications |
| Vocabulary Documentor Suite | `grapharch-documentors-vocabulary` | Annotated terms, term tables, vocabulary references, SKOS, SHACL queries, OWL and SHACL resource documentors |
| Pages Documentor Suite | `grapharch-documentors-pages` | Code, Data, dataset, schema, specification and chapter pages |
| Diagram Documentor Suite | `grapharch-documentors-diagram` | Fletcher, PlantUML and Mermaid fragments |
| Maturity Documentor Suite | `grapharch-documentors-maturity` | Maturity models and their overview |
| Metadata Documentor Suite | `grapharch-documentors-metadata` | Native header metadata, scope inclusion of collector uses |
| Publication Inventory Documentor Suite | `grapharch-documentors-inventory` | The publication inventory |
| RDF Documentor Suite | `grapharch-documentors-rdf` | A page for each RDF file, with the terms and instances it contributes first, and the indexes of ontologies, shape sets and taxonomies |
| Thing Documentor Suite | `grapharch-documentors-things` | A page for each thing the RDF files describe, and the lists of them by class |
| Use Case Documentor Suite | `grapharch-documentors-use-cases` | Use cases |
| Website Renderer Suite | `grapharch-renderers-website` | Multipage documentation websites: pages, navigation, search, themes, galleries, repository and project sites |
| Specification Renderer Suite | `grapharch-renderers-specification` | Standards-style HTML as one document or as component-sized pages with shared family navigation |
| HTML Renderer Suite | `grapharch-renderers-html` | One static HTML document of a publication's shared content |
| PDF Renderer Suite | `grapharch-renderers-pdf` | The Typst document of a publication, its cover, software cover and document metadata |
| RDF Renderer Suite | `grapharch-renderers-rdf` | One file per declared RDF format of an RDF target |
| Ontology Formats Renderer Suite | `grapharch-renderers-ontology-formats` | Each ontology page's original file, byte for byte, and every RDF and OWL 2 serialization of it, published beside the page |
| OWL Class Diagram Renderer Suite | `grapharch-renderers-class-diagram` | The fragment renderer that turns class-diagram blocks into linked HTML and Typst figures |
| Bookshelf Renderer Suite | `grapharch-renderers-bookshelf` | Module books and the native book workers that compile them |

Crates shared by the suites of one kind are not suites and have singular
names: `grapharch-collector-support`, `grapharch-documentor-support` and
`grapharch-render-engine`.

The render engine holds what several renderer suites share and no writer of
its own: the plan model and publication manifest, content entries, Markdown
markup and its HTML and Typst conversions (code, syntaxes, callouts,
footnotes, table captions, RDF tables, normative keywords), publication
identity (title, status, release rows, people, authority and logo), the
generator build identity, page routes, the Typst theme, compile engine and
PDF standards, files, owned files, staging, records and quality and
provenance, image data, the stylesheets several suites embed, and the common
page components: the site bar, ontology cards, credits, notices, diagram
notes and PDF download links. The engine reaches a website's link catalogue
only through its `SiteLinks` trait, which the Website suite implements, so a
companion PDF can resolve website links without the engine or the PDF suite
depending on the Website suite.

Each stage has one registration point in the app that maps a component kind
to its suite crate: `registry::collectors` builds every configured collector
from its `CollectorKind`, over a local directory (`configured`) or a pinned Git
content tree (`pinned`), `registry::documentors` runs the documentors every
project gets (`ProjectDocumentor`) in their order and reads the ones it
configures (`DocumentorUse`), and `registry::renderers` (the `Publisher`) maps
each `Renderer` to a `RendererSuite` and hands it the plan. The kind enums
(`CollectorKind`, `DocumentorKind`, `Renderer`) live in `grapharch-core`, as does
`CollectorUse`, the one reader of the collectors a project configures.

Dependencies point one way: foundation crates ← `grapharch-core` ← suites,
support crates and the planner ← `grapharch`. Cargo enforces every edge, and
`tests/collecting/crate_graph.rs` keeps the graph equal to this list: the planner
depends only on core; the foundation crates, `grapharch-yaml` and
`grapharch-rdf-io`, depend on no other crate of the workspace, and any crate
may use them; the model crates, `grapharch-class-diagram` and
`grapharch-known-vocabularies`, depend only on core, and the suites, support
crates and app may use them; the preview server depends only on core, and
only the app depends on it; a suite depends only on core, its kind's support
crate and these declared suites:

- the Git suite depends on the Markdown, Image and RDF collector suites, and
  the Markdown suite on the Image suite;
- the OWL Class Diagram Renderer Suite sits below the render engine: it
  depends only on core, and the engine's Markdown pipeline, the Website and
  PDF suites and the Bookshelf suite depend on it to resolve class-diagram
  blocks;
- the Website suite depends on the Ontology Formats suite, which publishes
  each ontology page's file and its other serializations;
- the Bookshelf suite depends on the Specification and PDF suites, because
  each module book is a set of specification pages and a PDF.

The app's renderer registry also decides what a one-document target writes:
the HTML suite's document, the PDF suite's Typst document, or a specification
followed by the Typst source of its companion PDF edition. Test-only code may
use another stage's crates as fixtures (dev-dependencies), never the app and
never in a cycle; end-to-end tests that need the registries live in the app's
`tests/`.

A file that a crate embeds belongs to that crate's directory, because a
published crate contains only its own files. Assets several stages embed
live in the lowest crate that uses them and are exposed as constants:
`grapharch-core` embeds the ontology, the PDF and diagram fonts and the icon
sets; `grapharch-known-vocabularies` embeds the registry of known
vocabularies; the render engine exposes the shared stylesheets and Typst
theme.

To add a suite, create `crates/grapharch-<kind>s-<suite>` with its
`Cargo.toml` (workspace package fields, `grapharch-core` and the kind's
support crate as dependencies, an `include` list of its own files), a short
`README.md` naming its display name, add it to `[workspace.dependencies]`
with the exact workspace version, add its registry line in the app, and
declare any suite-to-suite edge in `tests/collecting/crate_graph.rs` and the list above.

All crates share the workspace version and are released together, once a day
or when somebody starts the release by hand. Pull requests and `main` are
built and tested on Linux; a release tests Windows and macOS first and
publishes nothing when they fail. The run then
publishes the newest release to crates.io in dependency order (core first, the app last),
skipping crates whose identical version is already published, so a rerun
after a partial failure resumes; see `packaging/publish_crate.py`.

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

An ontology with a specification is listed in Spec alone. Its Data page
remains the home of its file and links the canonical specification, but
the Data sidebar and landing page list only the ontologies that have no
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
the workspace crates; implementation status is recorded on the [status page](../status.md).

The KG of a build is an embedded Oxigraph store, in memory or on disk. A SPARQL
endpoint is a collection source: specialized CONSTRUCT/DESCRIBE collectors read
it, and nothing is written to it. See
[SPARQL endpoints](../../usage/sparql-endpoints.md) for configuration.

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
