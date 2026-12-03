---
title: Website sections
parent: Usage
nav_order: 4
permalink: /usage/site-sections/
grapharch:
  subject: urn:grapharch:docs:usage:site-sections
---
# Website sections

A website built with `grapharch build` groups its pages into four primary
sections, always in this order:

| Section | Landing page | Contains |
| --- | --- | --- |
| **Documentation** | the home page | the README, guides and every other authored page |
| **Code** | `/code/` | what the source code delivers, such as its module tree |
| **Data** | `/data/` | data and metadata, such as declared data elements |
| **Repository** | `/repository/` | releases, packages, licensing and contribution facts |

Each section with content has a header tab, a landing page and its own
sidebar. A section without content is omitted: a repository of Markdown
guides shows only Documentation and Repository, and a repository without
license, manifest or contribution facts shows no Repository tab.

The landing page of Code and Data is a table with one row per subsection that
has pages: its name links the subsection's first page, and the count says how
many entries it lists. The sidebar of a Code or Data page lists every such
subsection under its name, with that subsection's pages as a tree. The
Documentation sidebar lists only Documentation pages. The Repository landing
page lists its four topics with a short summary of each.

## Sidebar headings

Every sidebar renders through one shared component. A heading names a real
grouping, never a placeholder and never the current section, which its tab
already shows:

- In Code and Data, each subsection with pages is a heading, such as
  **Modules**, **Datasets** or **Shapes**, linked to its index page, with its
  pages directly beneath.
- In Documentation, a page with children is a heading over them: a folder
  whose README or index page exists, a MkDocs nav section or an mdBook part.
  In a zero-configuration build, a page joins the group of the nearest
  folder with a README or index page. [Architecture decision records](../collectors/adr.md)
  have their own **ADRs** group. Pages outside any group come first,
  without a heading; a flat set of pages has no heading at all.

Heading and item text align with the site title in the header and footer;
the current-page highlight extends to the left of that edge. Labels wrap only
after `/` or `-`. A page documenting a file is labelled with the file name;
where several files share a name, with their folder's README title or the
humanised folder name. The full path is the link's tooltip
(`ga:navigationHint`). A README without a heading is titled after its folder.

## How a page finds its section

A page belongs to a section by an RDF fact in the documentation knowledge
graph, never by its route or file location:

- a generated page names its subsection with `ga:siteSubsection`, and the
  subsection names its section with `ga:subsectionOf`;
- a section landing page is a `ga:SectionLandingPage` with `ga:siteSection`;
- website binding places every other selected page in
  `ga:DocumentationSection`.

The sections and subsections are declared in the engine catalogue
[`site-sections.ttl`](../other/ontology/site-sections.ttl), which every build
retains in its graph. `ga:sectionOrder` orders the tabs, and within a section
the landing rows and sidebar groups; `ga:sectionRoute` places a landing page.
The pages, their section facts and the landing pages are part of the pinned
graph, so a site rendered from an exported graph has the same sections.

| Section | Subsection | Order | Pages |
| --- | --- | --- | --- |
| Code | Deliverables | 10 | one page per deliverable |
| Code | Modules | 20 | packages and modules; symbol pages are reached from them |
| Data | Datasets | 10 | one page per data file homed there, see [one home per file](#one-home-per-file) |
| Data | Data Elements | 20 | one page per declared data element concept |
| Data | Ontologies | 30 | one page per RDF file that declares an `owl:Ontology`, or classes or properties without one |
| Data | Taxonomies | 40 | one page per RDF file that declares a `skos:ConceptScheme` |
| Data | Shapes | 50 | one page per RDF file that declares SHACL node or property shapes |
| Data | Schemas | 60 | one page per database or data schema file, see below |

## Datasets

The repository is one `dcat:Catalog`, also its one `dcat:Dataset`, with a
`dcat:Distribution` per data file. These are data files:

| Kind | Extensions |
| --- | --- |
| RDF | `.ttl`, `.nt`, `.nq`, `.trig`, `.jsonld`, `.rdf`, `.owl` |
| Tables | `.csv`, `.tsv`, `.parquet`, `.xlsx`, `.ods` |
| Records | `.json`, `.jsonl`, `.ndjson`, `.xml`, `.avro`, `.orc` |

Code, documentation and configuration are not distributions. Hidden
directories, `node_modules`, `target` and `vendor` are skipped, as are tool
configuration files such as `package.json`, `tsconfig*.json`, `pom.xml`,
`*.schema.json` and the GraphArch configuration itself: a site overlay or
a configured website's definitions file is neither a distribution nor a
page.

Each distribution records `dct:title`, `ga:distributionPath`,
`dcat:mediaType` (an IANA media type IRI), `dct:format`, `dcat:byteSize`,
`dct:modified` (the newest commit that changed the file) and, on its page, a
download link to the file at the documented commit on the forge. A bounded
schema preview is read without loading the file:

| Format | Preview |
| --- | --- |
| CSV, TSV | the header row, from at most the first 64 KiB |
| Parquet | leaf columns with physical types and the declared row count, from the footer alone (at most 4 MiB) |
| JSON, JSON Lines, JSON-LD | top-level keys of the first object, from at most the first 64 KiB; JSON-LD contexts are never fetched |
| Other RDF | statement count, and the 64 most used classes and predicates, parsed as a stream |
| XLSX, ODS, XML, Avro, ORC | no preview; the distribution is recorded without one |

A preview records at most 256 fields; `ga:previewTruncated` marks one that
stopped at its budget. The vocabulary is in
[`data.ttl`](../other/ontology/data.ttl).

## One home per file

Every data, schema and RDF file has exactly one home: one page, in one
section and at most one subsection, wherever the file sits in the
repository. A file in `src/` or `docs/` is placed by what it contains, not
by its folder. Authored Markdown is Documentation, source code is Code, and
data and RDF artefacts are Data. A zero-configuration build decides each
file's home once, before any of its pages is written, and records it as a
`ga:SourceFile` with `ga:filePath`, `ga:homePage`, `ga:homeSection` and,
in Data, `ga:homeSubsection`. Website binding fails the build when a file
has a page besides its home page, or when that page is in another
subsection.

The home follows the most specific thing the file declares, in this order:

| The file | Home |
| --- | --- |
| the RDF file that serves as the home page, when there is no README | Documentation, the home page |
| an RDF file whose SHACL node and property shapes outnumber its OWL classes and properties | Data → Shapes, `/data/shapes/<file>/` |
| an RDF file that declares an `owl:Ontology` | Data → Ontologies, `/data/ontologies/<file>/` |
| an RDF file that declares a `skos:ConceptScheme` | Data → Taxonomies, `/data/taxonomies/<file>/` |
| an RDF file that declares classes or properties (`owl:Class`, `rdfs:Class`, `rdf:Property` and the OWL property kinds) without an `owl:Ontology`: a vocabulary | Data → Ontologies |
| a schema file | Data → Schemas |
| any other data file, RDF instance data included | Data → Datasets, `/data/datasets/<path>/` |

The `<file>` segment of an ontology is its `vann:preferredNamespacePrefix`,
such as `/data/ontologies/ga/`; any other ontology, shape or taxonomy file is
named by its path, with separators as hyphens and without the extension,
such as `/data/shapes/other-ontology-publication-shacl/` for
`other/ontology/publication.shacl.ttl`. Two files with one route fail the
build with `colliding-data-route`.

Datasets is the DCAT catalogue, so its index lists every distribution, but
a file homed in another subsection links to that home page instead of having
a second page: the Datasets sidebar lists only the files homed in Datasets,
and the landing page counts every listed file, with how many have their
own page there, such as `8 (2 with their own page)`. The distribution metadata, such as
format, size, download link and preview, is a **Distribution** section at
the end of the file's home page, wherever that is. Folding the metadata
into the one page keeps a file to one sidebar entry and one URL; a separate
"RDF reference" subsection would have listed each RDF file twice again.

A Python file in a repository with a `pyproject.toml` is collected code;
its home is Code, and it is not also read as a schema.

## RDF pages

An RDF file's page documents the named subjects it contributes first, with
the same term, SKOS and shape rendering in every subsection. Vocabulary
terms, the subjects typed with an RDF, RDFS, OWL, SKOS or SHACL class, come
first, each headed by its label, or else its compact IRI, with its IRI shown
once above its predicate table. A heading's anchor is its words in lower
case joined by hyphens, the colon of a compact IRI included: `ga:Project`
is `#ga-project`. IRIs are compacted with each ontology's
`vann:preferredNamespacePrefix`, then its `sh:declare` aliases, then the
`@prefix` directives of the Turtle files, then the well-known vocabularies;
one prefix bound to two namespaces at one level fails the build with
`conflicting-namespace-prefix`. The other subjects, instances of the file's
or other classes, follow under one **N instances** heading, so the page
outline lists the terms and a single entry for the instances. A subject
already documented by an earlier file is not repeated; a file whose subjects
are all documented elsewhere lists those files instead.

A page in Data is labelled like every other file page, with the file name,
or the folder's README title or humanised folder name where names collide,
and the full path as its tooltip. An ontology, taxonomy or shape set with a
declared ontology, concept scheme or shape is named after its title
(`dct:title`, else `skos:prefLabel`, `rdfs:label` or `sh:name`), verbatim,
and that one name is used in the sidebar, the page heading, the breadcrumb
and the specification's breadcrumb. A file that declares no titled root,
such as a module that only adds terms to another ontology, keeps its file
name; to give it a title, declare an `owl:Ontology` with a `dct:title` in
it. Each
model subsection's index page lists its files with the number of subjects
they document.

## Ontology pages and specifications

A file homed in Data → Ontologies that declares an `owl:Ontology` is an
ontology, listed in the sidebar's **Ontologies** group apart from the
**Datasets**. Its page begins with an **Overview** of what the ontology
declares about itself: its `dct:description` (or else `rdfs:comment`), IRI,
`owl:versionIRI`, `dct:publisher`, `dct:license` and `owl:imports`, the
number of classes and properties it defines, and its source files with a
link to the **Distribution** section. Nothing is inferred or fetched;
an annotation the ontology does not make is not shown.

The same build generates the ontology's specification, the standards-style
reference of the [specification renderer](specification-renderer.md) with
its PDF edition, at `/data/ontologies/<ontology>/specification/`, and the
Overview links it as **Read the specification**. No header link or second
build is needed. The specification is built in its own graph from the
ontology's source files alone, then retained in the website, so its term
fragments never replace the website's own. It documents the classes and
properties that are `rdfs:isDefinedBy` the ontology and takes its metadata
from the ontology:

| Specification metadata | From |
| --- | --- |
| title | the ontology's label, as on its page |
| abstract | `dct:description`, or else `rdfs:comment` |
| further introduction | `rdfs:comment`, when the abstract is the `dct:description` |
| status | **Generated preview**, with a statement that GraphArch generated it from the file and that nobody reviewed it |
| publisher | the website itself, named after the site title |
| date | `dct:modified`, else `dct:issued`, else the date Git last changed the file |
| this version, latest version | `owl:versionIRI` and the ontology IRI |
| license | the first HTTP(S) `dct:license` |
| namespace prefix | `vann:preferredNamespacePrefix` with `vann:preferredNamespaceUri`, or `sh:declare`; without one, terms are shown by IRI |

A term without one English label or definition is shown with its
annotation gaps instead of failing the build. When the specification cannot
be generated, the Overview says why instead of linking it, and the page
records the reason's code as `ga:specificationGap`:

| Code | Reason |
| --- | --- |
| `ontology-specification-non-http-identity` | the ontology IRI is not an HTTP(S) IRI to cite as its version |
| `ontology-specification-no-defined-terms` | no class or property of the file is `rdfs:isDefinedBy` the ontology |
| `ontology-specification-no-date` | neither the ontology nor Git dates the file |

The specification is a page of the website, not a separate site. It has
the site's header, with the umbrella strip and site bar where the profile
configures them, its search and colour-scheme toggle, the Data sidebar with
the ontology's page current, and the site footer. Its breadcrumb ends in
`<ontology> / Specification` and leads back to the ontology's page. The document's own table of
contents becomes the page's **On this page** outline, listing its sections
and their subsections; the standards-style content and the PDF edition are
the [specification renderer's](specification-renderer.md) own.

### One entry per ontology

Data → Ontologies groups files by ontology IRI, not by file. A file belongs
to an ontology when it declares that `owl:Ontology`, or when it declares
none and its terms are `rdfs:isDefinedBy` that ontology. Each ontology has
one sidebar entry, labelled with its `dct:title`, one Overview and one
specification, at the route of the file that declares it.

- The Overview lists every member file with a link to its page and counts
  the classes and properties of all of them that are `rdfs:isDefinedBy`
  the ontology.
- The specification documents the terms of all member files.
- A member file keeps its own page, beneath the ontology's at
  `/data/ontologies/<ontology>/<file>/`, which starts with
  **Part of** followed by the ontology's title and is not a separate sidebar entry. Its terms are
  documented in the specification, not on that page, when a configured
  target builds the specification.
- A file that declares its own ontology stays that ontology's entry; terms
  it marks `rdfs:isDefinedBy` another declared ontology list it on that
  ontology's Overview as well.

Membership problems are reported as warnings on the file's page and in the
build log, by code:

| Code | Meaning |
| --- | --- |
| `undeclared-ontology` | the file's terms are `rdfs:isDefinedBy` an ontology no collected file declares |
| `ambiguous-ontology-membership` | a file declaring no ontology has terms defined by more than one declared ontology; it sits beneath the first |
| `duplicate-ontology-declaration` | two files declare the same `owl:Ontology`; the build fails |

## Configured websites

A website configured with a `ga:Project` and website `ga:Target`, with its
own navigation, has the same Data section. The RDF files beneath its content
root, apart from the definitions file, are collected as Data pages instead
of downloads, each at its one home: an ontology under Data → Ontologies with
its Overview and specification, other RDF data under Data → Datasets. A
Markdown link to such a file leads to its page, whose **Distribution**
section links the file itself.

When a target of the project already builds a file's specification with
[`ga:ontologySource`](specification-renderer.md#document-reused-vocabulary),
that is the ontology's one specification: its Overview links the
configured destination, such as `spec/develop/`, which shares the site's
chrome in the same way, and no second specification is generated. The
GraphArch documentation does this for its publication ontology.

A profile that must not show the Data section omits it explicitly:

```turtle
doc:profile ga:omitSiteSection ga:DataSection .
```

Only `ga:DataSection` can be omitted. Without the statement the section is
shown; there is no implicit fallback.

## Schemas

Schema files are read as text and never executed, imported or compiled:

| Language | Files | Entities | Level |
| --- | --- | --- | --- |
| SQL DDL | `*.sql`, `*.ddl` | `CREATE TABLE` statements and their columns | Physical |
| JSON Schema | `*.schema.json` | the titled root and each `$defs` or `definitions` entry, with properties | Unknown |
| Avro | `*.avsc` | every named record, nested ones included, with fields | Unknown |
| Protocol Buffers | `*.proto` | each top-level `message` and its fields | Unknown |
| GraphQL SDL | `*.graphql`, `*.graphqls`, `*.gql` | `type`, `input` and `interface` definitions with fields | Unknown |
| XML Schema | `*.xsd` | named top-level complex types and elements, with their elements and attributes | Unknown |
| OpenAPI | `openapi.*`, `swagger.*` (YAML or JSON) | `components.schemas` or `definitions`, with properties | Unknown |
| dbt | `*.yml`, `*.yaml` under a `models` directory | each model and its documented columns | Physical |
| Prisma | `*.prisma` | each `model` and its fields | Physical |
| Django, SQLAlchemy | `models.py`, or `*.py` under a `models` directory | classes deriving `models.Model` or a declarative base, with their column assignments | Physical |

The level is physical where the language declares database tables and
otherwise recorded as `ga:UnknownLevel`; GraphArch does not guess it. A file
that declares no entity is not recorded. A schema file is read up to 1 MiB:
a longer SQL, Protobuf, GraphQL, Prisma or Python file is read up to that
point and marked truncated, and a longer JSON, YAML or XML document fails
the build. A Python models file is a schema, not collected code, unless the
repository has a `pyproject.toml`.

Each schema is a `ga:DataSchema` with `ga:schemaPath`, `ga:schemaLanguage`,
`ga:modelingLevel` and its `ga:SchemaEntity` entries, each with
`ga:entityName` and `ga:schemaField` fields. A `*.schema.json` file is a
schema, not a data distribution.

## Add a subsection

A documentor contributes a subsection in three steps; no renderer change is
needed.

1. Declare the subsection in `site-sections.ttl`:

   ```turtle
   ga:DeliverablesSubsection a ga:SiteSubsection ;
       rdfs:label "Deliverables"@en ;
       dct:description "Libraries, binaries and packages the source builds."@en ;
       ga:subsectionOf ga:CodeSection ;
       ga:sectionOrder 10 .
   ```

   Leave gaps in `ga:sectionOrder` so later subsections can fit between.
   `ga:subsectionPageClass` restricts the sidebar tree and the landing count
   to pages of one class, as Modules does with `ga:CodeModulePage`.

2. In the document stage, give every generated page of the subsection
   `ga:siteSubsection ga:DeliverablesSubsection`, and exactly one of them, the
   page that heads the subsection, `a ga:SubsectionIndexPage`. Other pages
   name their parent page with `ga:parentTopic`, which forms the sidebar
   tree. A subsection with pages but no index page fails the build.

3. Run the documentor in `website::bind` before
   `document::site_sections::document`, which writes the landing pages from
   the subsections that have pages. Website binding counts subsection pages as
   generated, not authored, pages.

The landing page then gains a row for the subsection, the sidebar a group, and
the section a tab if it had no content before. A page placed in an undeclared
subsection, or in two sections, fails the build.

## Overlays

A [site overlay](site-overlays.md) layers onto the sections as onto the other
generated regions. A `ga:navigation` tree for the `"primary"` region replaces
the Documentation tab; the Code and Data tabs follow it, then Repository. A
`"sidebar"` tree replaces the Documentation sidebar only. Code and Data keep
their generated sidebars.
