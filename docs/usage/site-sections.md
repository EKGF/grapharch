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
| Code | Modules | 20 | packages and modules; symbol pages are reached from them |
| Data | Datasets | 10 | one page per data file, see below |
| Data | Data Elements | 20 | one page per declared data element concept |
| Data | Ontologies | 30 | one page per RDF file that declares an `owl:Ontology` |
| Data | Taxonomies | 40 | one page per RDF file that declares a `skos:ConceptScheme` |
| Data | Shapes | 50 | one page per RDF file that declares SHACL node or property shapes |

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
`*.schema.json` and the GraphArch configuration itself.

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

## Ontologies, taxonomies and shapes

Every RDF file still gets one reference page documenting the named subjects
it contributes first, with the same term, SKOS and shape rendering as before.
A file that declares an `owl:Ontology` is placed in Ontologies at
`/data/ontologies/<file>/`; otherwise one with SHACL shapes in Shapes at
`/data/shapes/<file>/`; otherwise one with a `skos:ConceptScheme` in
Taxonomies at `/data/taxonomies/<file>/`. The page is named after that
ontology, first shape or concept scheme. Each subsection's index page lists
its files with the number of terms they document. Other RDF files keep their
`/reference/<file>/` page under Documentation, and an RDF file that serves as
the home page stays the home page. Every RDF file is also a distribution in
Datasets.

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
