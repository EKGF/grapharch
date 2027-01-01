---
title: Chapters
parent: Usage
nav_order: 4
permalink: /usage/chapters/
grapharch:
  subject: urn:grapharch:docs:usage:chapters
---
# Chapters

A website built with `grapharch build` groups its pages into
chapters, always in this order:

| Chapter | Landing page | Contains |
| --- | --- | --- |
| **Documentation** | the home page | the README, guides and every other authored page |
| **Use cases** | `/uc/` | one page per use case, story, outcome and persona, see [use cases as website pages](use-case-trees.md#use-cases-as-website-pages) |
| **Code** | `/code/` | what the source code delivers, such as its module tree |
| **Data** | `/data/` | data and metadata, such as declared data elements |
| **Spec / Specs** | `/spec/`, or the one edition itself | standalone specifications discovered from OWL ontologies or rendered from [publication definitions](#spec) |
| **Repository** | `/repository/` | releases, packages, licensing and contribution facts |

Each chapter with content has a header tab, a landing page and its own
sidebar. A chapter without content is omitted: a repository of Markdown
guides shows only Documentation and Repository, a repository without
license, manifest or contribution facts shows no Repository tab, and a
repository without a published specification shows no Spec tab.

The landing page of Code and Data is a table with one row per section that
has pages: its name links the section's first page, and the count says how
many entries it lists. The sidebar of a Code or Data page lists every such
section under its name, with that section's pages as a tree. The
Documentation sidebar lists only Documentation pages. The Repository landing
page lists its four topics with a short summary of each.

Up to 512 Documentation pages, the sidebar of every Documentation page shows
the whole tree. A larger website opens only the way to the current page: its
siblings and the pages beneath it. Other folders are links that say how many
pages are directly beneath them. Of more than 256 pages at one level the
sidebar shows the 100 around the current page, after a link **All N** to the
list of all of them: at the end of the folder's own page, or on
`documentation-pages.html` for the top level. Search, **Previous** and **Next**
cover every page.

A sidebar menu of more than 8 KB is not repeated in every page. It is in one
file in `grapharch-parts/`, and the pages with the same menu load that file and
show the menu before the reader sees the page. This works on every static host,
and also when a page is opened from disk. Without JavaScript, such a page shows
only the way to itself: its own link and those above it. A page with a smaller
menu has all of it. The website writes the folder itself, so no page can have
that address.

## Sidebar headings

Every sidebar renders through one shared component. A heading names a real
grouping, never a placeholder and never the current chapter, which its tab
already shows:

- In Code and Data, each section with pages is a heading, such as
  **Modules**, **Datasets** or **Shapes**, linked to its index page, with its
  pages directly beneath.
- In Documentation, a page with children is a heading over them: a folder
  whose README or index page exists, a MkDocs nav section or an mdBook part.
  In a zero-configuration build, a page joins the group of the nearest
  folder with a README or index page. [Architecture decision records](../collectors/adr.md)
  have their own **ADRs** group. Pages outside any group come first,
  without a heading; a flat set of pages has no heading at all.

Each heading collapses its group: its name still links the group's page,
and the chevron at the end of the row opens or closes it. A group starts
collapsed, except the top level of the sidebar and the group that holds the
current page, which is always open so a reader never lands on a page whose
entry is hidden. The top level is the list of pages without a heading; in a
sidebar without such pages it is the first group. A reader's own choice is kept
per site in the browser and applies on every page, except that the current
page's group always opens. Without JavaScript, the groups of a menu that
is in the page start the same way and still open and close. Printing expands every group.

Heading and item text align with the site title in the header and footer;
the current-page highlight extends to the left of that edge. Labels wrap only
after `/` or `-`. A page documenting a file is labelled with the file name;
where several files share a name, with their folder's README title or the
humanised folder name. The full path is the link's tooltip
(`ga:navigationHint`). A README without a heading is titled after its folder.

## How a page finds its chapter

A page belongs to a chapter by an RDF fact in the documentation knowledge
graph, never by its route or file location:

- a generated page names its section with `ga:section`, and the
  section names its chapter with `ga:sectionOf`;
- a chapter landing page is a `ga:ChapterLandingPage` with `ga:chapter`;
- website binding places every other selected page in
  `ga:DocumentationChapter`.

The chapters and sections are declared in the engine catalogue
[`chapters.ttl`](https://ekgf.org/grapharch/data/datasets/other/ontology/chapters.ttl/), which every build
retains in its graph. `ga:sectionOrder` orders the tabs, and within a chapter
the landing rows and sidebar groups; `ga:chapterRoute` places a landing page.
The pages, their chapter facts and the landing pages are part of the pinned
graph, so a site rendered from an exported graph has the same chapters.

| Chapter | Section | Order | Pages |
| --- | --- | --- | --- |
| Use cases | All use cases | 10 | one page per use case, beneath the one it is part of; its parts, stories and outcomes are reached from it |
| Code | Deliverables | 10 | one page per deliverable |
| Code | Modules | 20 | packages and modules; symbol pages are reached from them |
| Data | Datasets | 10 | one page per data file homed there, see [one home per file](#one-home-per-file) |
| Data | Things | 15 | one page per thing that the RDF files describe, by class, see [a page for every thing](#a-page-for-every-thing) |
| Data | Data Elements | 20 | one page per declared data element, at `/data-element/` |
| Data | Ontologies | 30 | one page per RDF file that declares an `owl:Ontology`, or classes or properties without one |
| Data | Taxonomies | 40 | one page per RDF file that declares a `skos:ConceptScheme` |
| Data | Shapes | 50 | one page per RDF file that declares SHACL node or property shapes |
| Data | Schemas | 60 | one page per database or data schema file, see below |

## Datasets

The repository is one `dcat:Catalog`, also its one `dcat:Dataset`, with a
`dcat:Distribution` per data file. These are data files:

| Format | Extensions |
| --- | --- |
| RDF | `.ttl`, `.nt`, `.nq`, `.trig`, `.jsonld`, `.rdf`, `.owl` |
| Tables | `.csv`, `.tsv`, `.parquet`, `.xlsx`, `.ods`, `.avro`, `.orc` |
| Records | `.json`, `.jsonl`, `.ndjson`, `.xml` |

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

### Files grouped by kind

Each distribution has one kind, `ga:distributionKind`: what the file is,
beyond its format. The collector recognises it from the file's format, its
path and the top-level fields of its preview, and reads nothing more of the
file. The first kind that fits is the file's kind:

| Kind | A file is of this kind when |
| --- | --- |
| RDF data | it is in an RDF syntax |
| Tables | it is CSV, TSV, Parquet, XLSX, ODS, Avro or ORC |
| CloudFormation | it is JSON and has the field `AWSTemplateFormatVersion`, or the fields `ParameterKey` and `ParameterValue`, or is in a directory named `cloudformation`, `cloud-formation` or `cfn` |
| API descriptions | it is JSON and has the field `openapi`, `swagger` or `asyncapi` |
| Configuration | it is JSON or XML and its name ends in `.config.json` or `.config.xml`, or is `config`, `configuration` or `settings` with `.json` or `.xml` |
| JSON documents | it is any other JSON or JSON Lines file |
| XML documents | it is any other XML file |

The Datasets sidebar has one entry per kind with a file homed in Datasets,
and each file's page beneath the entry of its kind. The entry opens the
page of the kind, at `data/dataset-kinds/<kind>/`, which lists its files.
The Datasets index lists the files by kind as well, and then the files
that another section documents. A page of a kind groups entries and is not
counted as one.

### Use case files

The files of [use case folders](use-case-trees.md#use-cases-as-website-pages)
are one dataset with one page, `data/datasets/use-cases/`, which lists them.
A website that shows the **Use cases** chapter documents these files there:
Datasets then has no sidebar entry and no row for the dataset, does not
count it, and names the page in one sentence of its index. The page keeps
its address and is a page of the Use cases chapter. A website
whose profile [omits Use cases](#omitting-a-chapter) lists the dataset in
Datasets, as its first row and as a sidebar entry.

A preview records at most 256 fields; `ga:previewTruncated` marks one that
stopped at its budget. The vocabulary is in
[`data.ttl`](https://ekgf.org/grapharch/data/ontologies/ga/other/ontology/data.ttl/).

## A page for every thing

RDF files describe things as well as vocabularies: berths, contracts, countries.
Each thing with an IRI and a type gets a page of its own, whatever its class.
The page shows what all files together state about it, the files that describe it,
and under **Referred to by** what refers to it. Links to the IRI anywhere on the
website lead to that page.

Terms of a vocabulary, such as classes, properties, concepts and shapes, stay on
the page of their ontology, taxonomy or shapes. Use cases, stories, outcomes,
personas and data elements have their pages in the chapters above. An instance
that a published specification documents stays there.

### Where they are

`/data/things/` lists the classes, and each class has a page that lists its
things. The page of a file lists the things it describes, with links. The address
of a thing is made of its class and its name:

| IRI | Class | Address |
| --- | --- | --- |
| `https://harbour.example/id/NorthQuay` | `h:Berth`, labelled "Berth" | `/berth/north-quay/` |
| `urn:uuid:5d1e8b30-0001-4f2a-8c11-9a8b7c6d5e01`, labelled "Day rate" | `h:Tariff` | `/tariff/day-rate/` |

- The name is the last part of the IRI. When that is only a number or a hash, it
  is the title of the page.
- A thing with several classes is at the address of its narrowest one, and on the
  list of each of the narrowest. Of several, the first by IRI counts. A thing that
  is only an `owl:NamedIndividual` is under `/named-individual/`.
- When several things of one class have the same name, each address ends in a
  part made of the IRI, such as `/berth/north-quay-1f3a90c2/`. The plain address
  then lists them all, so a reader who types it still gets there.
- A page that you wrote keeps its address; the thing beside it gets such a part.
- `/iri/` followed by the IRI without its scheme, with `_` for each `/`, leads to the
  page as well, such as `/iri/harbour.example_id_NorthQuay/`. Use it to link from
  elsewhere when you know only the IRI. A website has at most 65,536 of these addresses, and
  none for an IRI that makes one of more than 200 bytes.

### Their names

The title of a thing's page is its label, from `skos:prefLabel`, `rdfs:label`,
`sh:name` or a title of Dublin Core. A thing without one is named by the first of
these that it has:

1. an identifier that reads as a name: the value of a property of any vocabulary
   whose own name is `slug`, `notation` or `identifier`;
2. the last part of its IRI, as words: "North Quay" for `NorthQuay`;
3. an identifier that is only a number or a code.

When it has none of them, the title is the IRI. Links to a thing show the same name.
The quality report counts the things without a label once for each class.

### Several IRIs for one thing

Things that `owl:sameAs` connects share one page, at the address of the one that
states the most. Links to each of their IRIs lead there. An IRI that states nothing
else is listed as another name of the thing. One that states more, even only a
label, has a section on the page with what it states.

### Leave them out

A project says which pages it doesn't want: all of them, those of a class and the
classes beneath it, or those of one thing.

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix h: <https://harbour.example/> .

[] a ga:Project ;
    ga:omitOutput h:Measurement, <https://harbour.example/id/OldQuay> .
```

`ga:omitOutput ga:ThingPages` leaves out all pages of things. What is left out is
documented on the page of its file instead.

### Many things

A website holds at most 34,816 pages, and pages of authors, code and use cases have
their room first. When the pages of all things don't fit, the classes with the most
things have none, so that all other classes are complete. The build
[reports](build-policy.md#large-rdf-files) how many things that is and what to do.
The pages of files have their text first as well, so the terms of an ontology never
give way to things. A list of more than 1,000 things is on several pages. When the
pages of all things hold more than 4 MiB of Markdown, the PDF of the website leaves
them out, because a PDF that large takes too much memory to make. The preview image
for social media is the one of the class: an image for each thing would be most of
the website.

## One home per file

Every data, schema and RDF file has exactly one home: one page, in one
chapter and at most one section, wherever the file sits in the
repository. A file in `src/` or `docs/` is placed by what it contains, not
by its folder. Authored Markdown is Documentation, source code is Code, and
data and RDF artefacts are Data. A zero-configuration build decides each
file's home once, before any of its pages is written, and records it as a
[`ga:SourceFile`](../collectors/repositories.md#one-identifier-per-file)
with `ga:filePath`, `ga:homePage`, `ga:homeChapter` and, in Data,
`ga:homeSection`. Website binding fails the build when a file
has a page besides its home page, or when that page is in another
section.

The home follows the most specific thing the file declares, in this order:

| The file | Home |
| --- | --- |
| the RDF file that serves as the home page, when there is no README | Documentation, the home page |
| an RDF file whose SHACL node and property shapes outnumber its OWL classes and properties | Data → Shapes |
| an RDF file that declares an `owl:Ontology` | Data → Ontologies |
| an RDF file that declares a `skos:ConceptScheme` | Data → Taxonomies |
| an RDF file that declares classes or properties (`owl:Class`, `rdfs:Class`, `rdf:Property` and the OWL property kinds) without an `owl:Ontology`: a vocabulary | Data → Ontologies |
| a schema file | Data → Schemas |
| any other data file, RDF instance data included | Data → Datasets |

Each page's route follows the [stable route scheme](#stable-routes).

Datasets is the DCAT catalogue, so its index lists every distribution, but
a file homed in another section links to that home page instead of having
a second page: the Datasets sidebar lists only the files homed in Datasets,
and the landing page counts every listed file, with how many have their
own page there, such as `8 (2 with their own page)`. The distribution metadata, such as
format, size, download link and preview, is a **Distribution** section at
the end of the file's home page, wherever that is. Folding the metadata
into the one page keeps a file to one sidebar entry and one URL; a separate
"RDF reference" section would have listed each RDF file twice again.

A Python file is collected code, with or without a `pyproject.toml`; its home
is Code, and it is not also read as a schema. Only a file with database
models, in a repository without a `pyproject.toml`, is a schema instead. A Rust
file that no Cargo package holds is code too: it is documented as a crate of
its own, with the modules it declares.

Scripts and tests outside a package have no page: Python files in a repository
without a `pyproject.toml`, and Rust files outside a Cargo package, that are in
a `scripts/` or `tests/` directory or are named `test_*.py`. The build reports
how many it leaves out as one `loose-code-left-out` issue. Publish them with
[`ga:includeSourcePattern`](self-hosting.md#repository-aware-discovery), such as
`"scripts/**"`.

## Stable routes

The routes of Data pages and the anchors of terms are derived from IRIs and
paths only, so a page does not move when its file is regrouped or classified
differently because its content changed.

| Page | Route |
| --- | --- |
| a file with a `ga:permalink` in the site overlay | that permalink |
| a file that declares an `owl:Ontology`, whatever section is its home | `/data/ontologies/<slug>/` |
| a file that declares a `skos:ConceptScheme` and no ontology | `/data/taxonomies/<slug>/` |
| any other ontology, shape or taxonomy file | `/data/ontologies/<path>/`, `/data/shapes/<path>/` or `/data/taxonomies/<path>/` |
| a dataset | `/data/datasets/<path>/` |
| a schema | `/data/schemas/<path>/` |
| the specification generated from an ontology | `/spec/<slug>/` |
| a specification of the publication definitions | `/spec/<slug>/`, or `/spec/<slug>/<version>/` |
| the Spec landing page | `/spec/` |
| the PDF edition of a specification | `/pdf/<slug>.pdf`, or `/pdf/<slug>-<version>.pdf` |

`<slug>` is the ontology's or concept scheme's readable slug, lowercase
ASCII words joined by hyphens, at most 64 bytes, chosen in this order:

1. a `ga:slug` the [overlay](#overlays) states on its IRI, such as
   `<https://example.org/cargo-types/> ga:slug "freight" .`;
2. its `vann:preferredNamespacePrefix`, such as `ga`, else the prefix the
   shipped [known-vocabulary registry](#vendored-ontologies) gives a
   copy of a known vocabulary, such as `skos` or `dprod`;
3. the meaningful words of its IRI path: without the host, generic segments
   (`ontology`, `spec`, `vocab`, `ns`, `def`, `schema` and the like), dates
   and versions, a repeated last segment and a `.ttl`, `.owl` or `.rdf`
   extension, camel case split, keeping the last words within 64 bytes.
   `https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations/` reads
   `fibo-fnd-relations`, and `urn:example:notes` reads `example-notes`;
4. the IRI's host, when no word remains.

Slugs are compared without case across Data sections. When two collide,
a declared slug keeps it, else the IRI first in order does, and each other
takes `-` and six hex digits of the SHA-256 of its IRI, such as
`harbour-1a2b3c`, with a `qualified-ontology-slug` informational issue in
the quality report. When that is taken too, as when two files declare the
same IRI, the hash also covers the file's path, and then a counter, so the
build never fails on a slug.

A specification that publication definitions declare keeps its folder
beneath `/spec/`. When one generated from an ontology would get the same
name, the generated specification and its PDF take such a hash instead,
with the same informational issue. The ontology's Data page keeps its
address.

`<path>` is the file's path from the repository root, extension included,
such as `/data/shapes/other/ontology/publication.shacl.ttl/`, with every
byte other than a letter, digit, `.`, `_` or `-` written as `~` and two hex
digits, so two paths never share a route. When two files still claim one
route, compared without case as case-insensitive file systems do, such as
two equal permalinks, the later file in path order is published at the
first free route numbered `-2`, `-3`, … beside it and the build reports
`colliding-data-route`; give one of them another permalink.

Every ontology and concept scheme page can also be reached by its IRI
alone, through a redirect at `/iri/<IRI>/` that keeps any fragment, so other
websites can link a term without knowing the page's slug. `<IRI>` drops an
`http://` or `https://` scheme and one trailing `/` or `#`, writes each `/`
as `_` and every other byte than a letter, digit, `.` or `-` as `~` and two
hex digits: `https://spec.example.org/fnd/Relations/` is reached at
`/iri/spec.example.org_fnd_Relations/`. When several pages share that
route, because one IRI names pages of several files or two IRIs differ only
in that scheme, trailing separator or case, it leads to the first page in
IRI and path order.

A permalink pins the route of one RDF file's page in the
[overlay](#overlays):

```turtle
<urn:example:overlay> a ga:SiteOverlay ;
    ga:filePermalink [ ga:sourcePath "vocab/core.ttl" ; ga:permalink "/core/" ] .
```

The path must name a collected RDF file with a page, other than the home
page; a permalink cannot claim the site root.

Each term and instance on a page is anchored by its IRI's local name, the
part after the last `#`, `/` or (for an IRI with neither) `:`, as
`#term:<local name>`, with bytes other than letters, digits, `_` and `-`
written as `.` and two hex digits: `…/Relations/hasName` is
`#term:hasName`. The `term:` prefix keeps term anchors apart from heading
anchors. When two terms of one page share a local name, the one in the
namespace of the page's naming IRI keeps the plain anchor, or else the first
in IRI order; the others are `#term:<local name>-` followed by the first 16
hex digits of the SHA-256 of their IRI.

## RDF pages

An RDF file's page documents the named subjects it contributes first, with
the same term, SKOS and shape rendering in every section. Vocabulary
terms, the subjects typed with an RDF, RDFS, OWL, SKOS or SHACL class, come
first, each headed by its label, or else its compact IRI, with its IRI shown
once above its predicate table. A heading's anchor is its words in lower
case joined by hyphens, the colon of a compact IRI included: `ga:Project`
is `#ga-project`. IRIs are compacted with each ontology's
`vann:preferredNamespacePrefix`, then its `sh:declare` aliases, then the
`@prefix` directives of the Turtle files and the `xmlns:` declarations of the
RDF/XML files, then the well-known vocabularies;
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
model section's index page lists its files with the number of subjects
they document.

## Ontology pages and specifications

A file homed in Data → Ontologies that declares an `owl:Ontology` is an
ontology. The sidebar's **Ontologies** group, apart from the **Datasets**,
lists it for as long as it has no specification, see
[Spec and Data](#spec-and-data). Its **Overview** shows the ontology's description, class and
property counts, and a link to its specification. The description comes from
`dct:abstract`, then the OMG's `sm:fileAbstract`, then `dct:description`, then
`skos:definition` and the like, then `rdfs:comment`.

The same build generates the ontology's specification, the standards-style
reference of the [specification renderer](specification-renderer.md), at
`/spec/<slug>/`, with its PDF edition at `/pdf/<slug>.pdf`, and the
Overview links it as **Read the specification**. No header link or second
build is needed. The specification is built in its own graph from the
ontology's source files alone, then retained in the website, so its term
fragments never replace the website's own. It documents the classes and
properties that the ontology defines: those that are `rdfs:isDefinedBy` it,
and those that name no ontology and whose IRI is the ontology's followed by
`#` or `/` and a name. The file's other subjects, such as its annotation
properties, follow on the ontology's page, after its Overview. That page also
lists the file's individuals, each of which has a page of its own. A
term of a well-known or imported vocabulary that the file only declares is on
neither. The specification takes its metadata from the ontology:

| Specification metadata | From |
| --- | --- |
| title | the ontology's label, as on its page |
| abstract | the first of `dct:abstract`, `sm:fileAbstract`, `dct:description`, `skos:definition` and `rdfs:comment` that the ontology has |
| further introduction | the others of these, without repetition |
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
| `ontology-specification-no-defined-terms` | no class or property of the file belongs to the ontology: it is neither `rdfs:isDefinedBy` it nor extends its address with a name of its own |
| `ontology-specification-no-date` | neither the ontology nor Git dates the file |

For one published ontology specification, **Spec** opens the standalone
document directly. For several ontology specifications, **Specs** opens the
ontology family overview at `/spec/`. Each card shows the description and
counts and links to the corresponding document. The standard specification
renderer provides the document layout, table of contents, search and PDF
edition.

### One entry per ontology

Data → Ontologies groups files by ontology IRI, not by file. A file belongs
to an ontology when it declares that `owl:Ontology`, or when it declares
none and its terms are `rdfs:isDefinedBy` that ontology. Each ontology has
one sidebar entry, labelled with its `dct:title`, one Overview and one
specification, at the route of the file that declares it.

- The Overview counts the ontology's classes and properties across its files.
- The specification documents the terms of all member files.
- A member file keeps its own page, beneath the ontology's at
  `/data/ontologies/<ontology>/<file>/`, which starts with
  **Part of** followed by the ontology's title and is not a separate sidebar
  entry. The terms that the specification documents are not repeated there.
- A file that declares its own ontology stays that ontology's entry; terms
  it marks `rdfs:isDefinedBy` another declared ontology contribute to that
  ontology's counts.

Membership problems are quality issues: they appear on the file's page, in
the build log and in the Data chapter's quality-issues report, and `--strict` fails the
build after the site is written. By code:

| Code | Meaning |
| --- | --- |
| `undeclared-ontology` | the file's terms are `rdfs:isDefinedBy` an ontology no collected file declares, other than a well-known vocabulary such as SKOS |
| `ambiguous-ontology-membership` | a file declaring no ontology has terms defined by more than one declared ontology; it sits beneath the first |
| `duplicate-ontology-declaration` | two files declare the same `owl:Ontology`; the first declares it and the second is read as a file declaring none (an error) |
| `too-many-defining-ontologies` | the file's terms name more than 64 defining ontologies; the first 64 are used |

### Vendored ontologies

Repositories often copy well-known vocabularies such as SKOS, DCAT or PROV.
GraphArch ships a registry of known vocabularies as RDF data
([known-vocabularies.ttl](https://ekgf.org/grapharch/data/datasets/other/ontology/known-vocabularies.ttl/)): the W3C,
DCMI and other common vocabularies, schema.org, EKGF's DPROD and EKG ontologies,
and the OMG Commons modules. Each entry gives the ontology IRIs, namespaces,
prefix, specification and term anchor pattern, publisher, licence, the
authoritative source repository where known, and the known versions. Each
version's official distributions carry a hash of their RDFC-1.0 canonical
N-Triples, so a copy matches whatever its format, prefixes or statement order.

Every ontology of Data → Ontologies is classified:

| Ontology | Provenance |
| --- | --- |
| Known IRI, content matches a known version | `ga:VendoredCopy` |
| Known IRI, content differs | `ga:ModifiedCopy`: the project's own derivative, with the terms it adds, removes or changes |
| Known IRI, and the repository is the vocabulary's authoritative source | `ga:AuthoritativeOntology`: the project's own |
| Not a known vocabulary | `ga:OwnOntology` |

A build of EKGF/dprod therefore treats DPROD as its own without configuration.
A site overlay overrides the registry:

```turtle
<urn:example:overlay> a ga:SiteOverlay ;
    ga:authoritativeFor <http://www.w3.org/2004/02/skos/core> ;   # own
    ga:vendored <https://example.org/copied/> ;                   # vendored
    ga:upstreamSpec <https://example.org/copied-spec/> .
```

`ga:authoritativeFor` and `ga:vendored` take an ontology IRI, or a namespace
ending in `#` or `/`. Each decision is recorded in the knowledge graph as a
`ga:OntologyProvenanceDecision` with its evidence: the matched vocabulary and
version, the copy's canonical hash, the source repository or the overlay
declaration.

A vendored ontology is listed under **Data → Vendored ontologies** rather than
Ontologies. The listing shows its publisher, version and licence, marks it
**External** and links its official specification. Its own page keeps the
same route and says which upstream version it copies. GraphArch generates no
specification, PDF or Spec entry for it. A term of a known vocabulary that no
page of the site documents, such as `skos:Concept` in a class's superclasses,
links to its anchor in the official specification. A vendored copy's terms
link there too, not to the copy, whose page lists no terms of its own. The
registry adds these mappings to the same namespace → term page model as
registered websites' `ga:termNamespace`; a registered website documenting a
namespace takes precedence.

A site can instead republish its vendored ontologies:

```turtle
<urn:example:overlay> a ga:SiteOverlay ;
    ga:vendoredOntologies ga:Publish .    # default: ga:Link
```

With `ga:Publish`, vendored ontologies stay under **Data → Vendored
ontologies**, and GraphArch also builds each one's specification at
`spec/<slug>/` with its PDF at `pdf/<slug>.pdf`, listed in Spec. Its status
reads `Republished from <publisher>, source: <specification>, licence: <licence>`, and the copy's page links the specification. Because the site now
documents the copy's terms, they link to the republished copy rather than to
the official specification, the same as the project's own ontologies; the
copy's page, the Vendored ontologies listing and the specification still link
the official specification as the authoritative source. Known vocabularies the
repository has no copy of keep linking their official specifications.

A discovered ontology without an English description, such as `dct:abstract`,
`dct:description` or `rdfs:comment`, still gets a specification. Its Abstract states the gap, and the build logs an
`ontology-without-description` warning.

Maintainers refresh the hashes with `.scripts/refresh-known-vocabularies.sh`,
which retrieves every listed distribution, regenerates
`known-vocabulary-digests.ttl`, and lists what changed or is no longer
available. Builds never use the network for this.

## Configured websites

A website configured with a `ga:Project` and website `ga:Target`, with its
own navigation, has the same chapters as a zero-configuration build:
Documentation, Code, Data and Repository, each generated in the same way.
Its authored pages are Documentation; authored primary navigation stands in
for the Documentation tab, and the Code, Data and Repository tabs follow it.
Code and Repository are read from the Git repository that encloses the
content root, so a site whose content is in `docs/` documents the crate
and the repository around it. `grapharch build --offline` reads
them from Git, package manifests and what earlier builds recorded of the forge.

The RDF files beneath its content root, apart from the definitions file,
are collected as Data pages instead of downloads, each at its one home: an
ontology under Data → Ontologies with its Overview and specification, other
RDF data under Data → Datasets. A Markdown link to such a file leads to its
page, whose **Distribution** section links the file itself.

When a target of the project already builds a file's specification with
[`ga:ontologySource`](specification-renderer.md#document-reused-vocabulary),
that is the ontology's one specification: its Overview links the
configured destination, such as `spec/develop/`, which shares the site's
chrome in the same way, and no second specification is generated. The
GraphArch documentation does this for its publication ontology.

### Ontology PDFs

GraphArch never publishes one PDF per file. The smallest PDF covers one
ontology IRI, including every file whose terms belong to it. Ontologies of a
known vocabulary family are grouped into larger PDFs while the estimated size
stays within a bound. The estimate is the number of classes and properties
the ontologies define, and the default bound is 1500 terms.

- If the family's ontologies fit within the bound, they share one PDF, named
  after the family, such as `pdf/fibo.pdf`.
- Otherwise, each module whose ontologies fit gets one PDF, such as
  `pdf/fibo-fnd.pdf`.
- An ontology in neither kind of group keeps its own `pdf/<slug>.pdf`.

The shipped registry lists the families and their modules. FIBO's modules
(FND, BE, FBC, IND, SEC, DER, LOAN, MD, CAE, BP) are matched by IRI
namespace; each vocabulary of the OMG Commons and EKGF families is a module
of its own. Each grouped ontology's specification links its group's PDF.
The grouping is recorded in the knowledge graph as a `ga:PdfGroup` with its
level, members, estimated term count and route. A site overlay can cap the
grouping or change the bound:

```turtle
<urn:example:overlay> a ga:SiteOverlay ;
    ga:pdfGranularity ga:PerModule ;   # ga:PerOntology, ga:PerModule or ga:PerFamily (default)
    ga:pdfTermBound 800 .
```

With the PDF opt-out (`ga:disableRenderer ga:TypstRenderer`), the site
publishes no PDF at all, grouped or not. A group that fails to render,
or has an ontology of more than 8 MiB as N-Triples, is reported as a
`pdf-group-failed` warning, and its ontologies keep their own PDFs.

### Omitting a chapter

Every built-in chapter is shown unless the profile omits it:

```turtle
doc:profile ga:omitChapter ga:CodeChapter, ga:RepositoryChapter .
```

`ga:DocumentationChapter`, `ga:CodeChapter`, `ga:DataChapter`,
`ga:UseCasesChapter`, `ga:RepositoryChapter` and `ga:QualityChapter` can be
omitted. An omitted
Code, Data or Use cases chapter is not generated; an omitted Repository chapter has no tab or pages, though
its facts still describe Code's deliverables; an omitted Documentation
chapter has no tab, while its pages stay reachable from the home page and
the navigation. Any other `ga:omitChapter` value is ignored and reported as
`invalid-omitted-chapter`.

### Custom chapters

The definitions can declare chapters of their own, shown as tabs among the
built-in ones. A custom chapter holds authored pages, grouped in sections
that name the files or folders of their pages, relative to the content
root, with `ga:sectionPath`:

```turtle
doc:handbook a ga:Chapter ;
    rdfs:label "Handbook" ;
    dct:description "How to run a harbour."@en ;
    ga:chapterRoute "handbook/" ;
    ga:sectionOrder 25 .
doc:handbook-practice a ga:Section ;
    rdfs:label "Practice" ;
    ga:sectionOf doc:handbook ;
    ga:sectionOrder 10 ;
    ga:sectionPath "handbook" .
```

`ga:sectionOrder` places the tab among the built-in chapters (Documentation
10, Code 20, Data 30, Repository 40) and the section in the sidebar. The
folder's `README.md` or `index.md` heads its section, else its first page in
path order; the section's other pages are beneath it. When one of the
chapter's pages has the chapter's route, as the folder's README does here,
it is the chapter's landing page; otherwise a landing page listing the
sections is generated there. A page in a section is no longer a
Documentation page. A website declares at most 8 chapters and 32 sections
of its own.

A declaration is never fatal. Each problem is a quality issue, and the
fallback is applied:

| Problem | Fallback | Code |
| --- | --- | --- |
| no `rdfs:label` or `dct:title`, or several | the IRI's last segment, or the first label | `invalid-chapter-declaration` |
| no `ga:chapterRoute`, or an invalid one | a route from the label, such as `handbook/` | `invalid-chapter-declaration` |
| a route another chapter or another page has | the first free route numbered `-2`, `-3`, … beside it | `invalid-chapter-declaration` |
| no `ga:sectionOrder`, several, or not an integer | 35 for a chapter, after Data; the smallest; or the section's position | `invalid-chapter-declaration` |
| a section of an undeclared chapter, or of several | omitted, or the first chapter by IRI | `invalid-chapter-declaration` |
| a `ga:sectionPath` that is absolute, empty, uses `..` or names no page | ignored | `invalid-chapter-declaration` |
| a page two sections name | it stays in the first, by tab and sidebar order | `invalid-chapter-declaration` |
| a chapter without any section with pages | the chapter is omitted | `empty-chapter` (an error) |

GraphArch records each accepted chapter as a `ga:CustomChapter`, and each
section as a `ga:CustomSection`, which the chapter catalogue reads beside
the built-in chapters; `ga:chapterDeclaration` links it to the declaration.

### Site title

The project's `dct:title`, else the target's, names the publisher of
generated specifications; without either, "Untitled website" is used and
the build reports `missing-site-title`. Two targets whose `ga:ontologySource`
is the same file keep the first, by destination, and report
`duplicate-specification-target`; two published specifications sharing a
slug keep the first in display order and report
`duplicate-specification-route`. Both are errors under `--strict`.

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

## Add a section

A documentor contributes a section in three steps; no renderer change is
needed.

1. Declare the section in `chapters.ttl`:

   ```turtle
   ga:DeliverablesSection a ga:Section ;
       rdfs:label "Deliverables"@en ;
       dct:description "Libraries, binaries and packages the source builds."@en ;
       ga:sectionOf ga:CodeChapter ;
       ga:sectionOrder 10 .
   ```

   Leave gaps in `ga:sectionOrder` so later sections can fit between.
   `ga:sectionPageClass` restricts the sidebar tree and the landing count
   to pages of one class, as Modules does with `ga:CodeModulePage`.

2. In the document stage, give every generated page of the section
   `ga:section ga:DeliverablesSection`, and exactly one of them, the
   page that heads the section, `a ga:SectionIndexPage`. Other pages
   name their parent page with `ga:parentTopic`, which forms the sidebar
   tree. A section with pages but no index page fails the build.

3. Run the documentor in `website::bind` before
   `document::chapters::document`, which writes the landing pages from
   the sections that have pages. Website binding counts section pages as
   generated, not authored, pages.

The landing page then gains a row for the section, the sidebar a group, and
the chapter a tab if it had no content before. A page placed in an undeclared
section, or in two chapters, fails the build.

## Spec

A repository may declare how it is published as a specification: a
`ga:Project` with specification, specification-pages or PDF targets.
`grapharch build` finds these **publication definitions by content**: any
discovered RDF file that types a resource as a `ga:Project`, `ga:Target`,
`ga:Scope`, `ga:Profile`, `ga:SiteOverlay`, `ga:Navigation`,
`ga:SiteFooter`, `ga:CollectorUse` or `ga:DocumentorUse` is a definitions
file, wherever it lives. Discovery honours `.gitignore`, the default
exclusions and an overlay's exclusions. A definitions file is configuration:
it is never a page or a Data artefact. Files its definitions collect, such
as an ontology or shared Markdown, keep their one home in the site. Other files are read only
when a definition names them.

When one file declares a `ga:Project`, the build publishes it. When several
do, such as one definitions file per branch, the build lists them and publishes
none, unless [the project's own definitions](site-overlays.md#where-hints-count)
select the files to publish. A file that is not selected cannot use a collector
that reads from another address or runs a tool:

```turtle
[] a ga:Project ;
    ga:definitions "publication/definitions/develop.ttl", "publication/project-site.ttl" .
```

One build produces the whole site. Each selected project's specification
targets are built from the **current commit**, with the pipeline the
definitions are written for: a project that names its collectors
(`ga:collector`) is built from the commit's Git objects, as an exact-revision
build would, and needs the address of the website it is published in,
`--site-url` or the `ga:publicationUrl` of the site overlay or
[that website](site-overlays.md#where-hints-count), to derive each target's
version; a project without collectors is built from its
[family hints](ontology-families.md). Uncommitted edits are not part of such a
specification.

Every target renders in its own layout, the specification theme included.
The specification edition is published at `/spec/<slug>/`, or
`/spec/<slug>/<version>/` for one of several versions, where `<slug>` is the
project's `ga:slug`; any other target of the project is published beneath it
at its declared destination. A specification target that states its
`ga:thisVersion` beneath the address of the website is published there
instead. A target declared beneath the
project's own website destination keeps its declared place in the site. A
website target that the definitions publish as its own site, other than the
project's main website, is published there too. Specification pages carry a
thin **site bar** above their own layout: the site's name linking home, a
`← Specs` link back to the Specs landing page (or `← Spec` to the
website home when the tab opens a single edition), and a version switcher when the specification has several editions.
Links to a specification and its pages open in the same tab; only PDFs open
in a new one.

The chapter skips levels with a single choice:

| The site publishes | The tab opens |
| --- | --- |
| several specifications, or a paginated family edition with several ontologies | a landing page with one card per specification or ontology |
| one specification with several editions | a landing page with one version card per edition |
| one specification with one edition | the edition itself |

A specification with several editions in a site with several specifications
has its own page of version cards at `/spec/<slug>/`. The cards reuse the
resource-list presentation of [publication version pages](publication-versions.md).
The facts behind them are RDF in the documentation graph: each
`ga:PublishedSpecification` has a `ga:slug`, a `dct:title` and its
`ga:specificationEdition` entries, each a `ga:SpecificationEdition` with a
`dct:title` and a `ga:editionRoute`; the Spec tab of a single edition is a
`ga:ChapterShortcut`.

### Versions

By default a specification has one edition, the current commit. To publish
versions, name the branches or tags on its project with `ga:contentRevision`:

```turtle
<urn:example:project> ga:contentRevision "main", "develop" .
```

They apply to every target of the project. Revisions on a target replace those
of the project. Each version is built from the definitions at the current
commit, and its card shows the reference as its title. Say more only where that
does not fit:

```turtle
<urn:example:project> ga:contentRevision "develop", <urn:example:v1> .
<urn:example:v1> a ga:ContentRevision ;
    ga:gitRef "main" ; dct:title "1.0" ; ga:order 1 ;
    ga:definitions "publication/definitions/main.ttl" ;
    ga:publicationStatus "Frozen" ; ga:iconName "archive" ; ga:iconTone "accent" .
```

`ga:definitions` names another file that controls the build of this version.

Each version is one edition, published at `/spec/<slug>/<ref>/`. The
reference is a branch, a tag, a commit or an `origin/` remote branch. One that
the clone does not have is fetched from the clone's own `origin` into the
user's cache, so the clone itself does not
change. An offline build uses what an earlier build fetched. When a reference
cannot be read, the build publishes the rest and exits with an error, so a
deployment stops; `grapharch serve` reports it and shows what it has. Two
references with the same address, such as `v1.0` and `v10`, fail the build.
Versions need definitions that name their collectors.

A version that is already published somewhere else in the website keeps its
address when you state it:

```turtle
<urn:example:v1> ga:thisVersion <https://example.org/finance/spec/main/> .
```

With the website at `https://example.org/finance/`, this version is published
at `/spec/main/`. Its address ends in the name of its reference, so the other
versions and the pull request previews follow it, at `/spec/<ref>/`. When the
stated addresses do not share one folder, state the address of every version;
otherwise the build fails. An address outside the website has no effect on the
place.

#### Further addresses

A `ga:routeAlias` keeps an earlier address of a version working:

```turtle
<urn:example:develop> a ga:ContentRevision ;
    ga:gitRef "develop" ; ga:routeAlias "/spec/" .
<urn:example:specification> ga:routeAlias "specification/" .
<urn:example:ontology-files> ga:routeAlias "./" .
```

On a `ga:ContentRevision` it is a folder of the website: here `/spec/` leads to
`develop`, and `/spec/shapes/` to its page `shapes/`. On a target it is a folder
of each version that has the target, previews included: `specification/` leads
to the version's own pages, and `./` puts the files of an RDF target beside
them. A value of a target that starts with `/` is a folder of the website, and
`/` puts the files of an RDF target beside its home page. Only one version can
have such an address, so state a `ga:contentRevision` on the target when several
declared versions have it. Previews never get one.

Each page there redirects to the published page, with a canonical link, and
keeps the query and the fragment, such as `#term`. Data files, documents and
images are copies, since the programs that read them do not follow the redirect
of a page. An alias of something else that the website publishes fails the
build.

An ontology with a page of its own can keep an earlier address of that page:

```turtle
<https://example.org/ontology/berth> ga:routeAlias "/spec/berth/" .
```

Links to `/spec/berth/` and `/spec/berth/#Berth` then lead to the page about the
ontology. A value without a leading `/` is a folder of each version. The build
fails when the specification has no page for the ontology, and when two versions
would have the same address.

A specification publishes an image under a name made from its content. Give the
image a name that stays the same when others show it or link to it:

```turtle
<urn:example:model-image> a ga:CollectorUse ;
    ga:collectorType ga:ImageCollector ;
    ga:sourcePath "assets/model.svg" ; ga:source "assets/model.svg" ;
    ga:asset <urn:example:model-svg> .
<urn:example:model-svg> ga:routeAlias "assets/model.svg" .
```

The unchanged file is then at `assets/model.svg` in each version.

When `/spec/` leads to a version, the list of versions is at `/spec-versions/`.

#### Pull request previews

Add `ga:OpenPullRequests` to publish every open pull request as a preview
beside the versions:

```turtle
<urn:example:project> ga:contentRevision "main", ga:OpenPullRequests .
```

A preview is published at `/spec/<slug>/pr-<number>/`, with the pull request's
title on its card. GraphArch reads the list from GitHub; a private repository
needs `GITHUB_TOKEN`. The build prints each open pull request that gets no
preview, and why:

- it comes from a fork, whose content is never built;
- a bot opened it, such as one that updates dependencies;
- its branch is already published as a version;
- its content cannot be built, or has issues that `--strict` does not allow;
- the specification has 16 versions already, and newer pull requests are open.

None of these fails the build. A list that cannot be read, for example in an
offline build, does: otherwise a deployment would remove the previews that are
online.

### Spec and Data

An ontology has one home: its page in **Data → Ontologies**, under the
[one-home rule](#one-home-per-file). The Specs family overview links each
card directly to the corresponding specification.

An ontology that has a specification is listed once, in **Specs**. Its
Data page keeps its address and its content: the Overview with the link to
the specification, the file's other subjects, its individuals, its
downloads and its Distribution section. That page is no entry of the Data
sidebar and the Data landing page does not count it. The Datasets index
still links it, among the files that another section documents, and so
does the specification. A section all of whose pages have a specification
has no sidebar group and no row on the landing page. A [vendored copy](#vendored-ontologies) stays listed in its section, also
when its specification is republished: that it is a copy is what Data says
of it. An ontology without
a specification, for the reasons [above](#ontology-pages-and-specifications),
stays an entry of Data → Ontologies.

### A project home page

A Markdown page that claims the site root with `permalink: /`, other than the
root README, is the home page; it is found by content, wherever it lives. The
Markdown pages in its folder are the project's pages: they lead the header in
`nav_order`, before Documentation, Code, Data, Spec and Repository, and they
belong to the Project chapter, which has no tab of its own. The home page itself
is not in the menu, because the site title already leads to it. A page with
`nav_exclude: true` is not in it either, but keeps its address. The header lists
up to 512 of the others; a `project-pages-not-in-header` warning says when there are
more. The README moves to `readme/`, which the Documentation tab then opens; a
repository without a README or other documentation has no such tab. When the selected
definitions include a project whose only target is a website, or whose
website contains its other targets, its `dct:title` titles the site and
its website profile refines the generated site, as an overlay's would: a
project theme such as `ga:EkgfProjectTheme` keeps its header, footer and
brand, lays out the project pages in its project layout and gives the
generated chapters the standard sidebar body. An overlay beside it then
only selects and excludes sources; declaring a theme, navigation or footer
in both fails the build.

The home page of an [example or another
project](../collectors/markdown-files.md#websites-of-examples) in the
repository is not that of the website.

### Lenient builds

A zero-configuration build without `--strict` warns instead of failing on
content a target cannot draw: a Mermaid diagram that GraphArch cannot draw,
such as a sequence diagram or one with a mistake, stays its fenced source as a
code block, with an `unsupported-mermaid-diagram` warning, and raw HTML in Markdown is omitted
from the companion PDF with an `unsupported-raw-html` warning, while the
website keeps what it supports. `--strict` fails on both.

## Overlays

A [site overlay](site-overlays.md) layers onto the chapters as onto the other
generated regions. A `ga:navigation` tree for the `"primary"` region replaces
the Documentation tab, unless a project home page moved the README; the
Code, Data and Spec tabs follow it, then Repository. A
`"sidebar"` tree replaces the Documentation sidebar only. Code and Data keep
their generated sidebars.

## Quality

The **Quality** chapter shows what GraphArch checked and everything it found.
A website has it when it has the Data or the Repository chapter, and RDF data
was checked or something was found.

- **Overview** (`quality-issues-overview.html`) counts the errors, warnings and
  notes, by kind and by chapter. It also says whether the RDF data was checked:
  how many sources, how many facts they state, how many facts follow from them,
  and with which version of inference-engine. So a website without issues never
  looks the same as one whose data was not checked.
- **A page for each kind of issue** (`quality-issues-of-<code>.html`) says what
  the kind means, and lists each issue with its file and line, a suggestion,
  and a link to the page that it is about.
- **All issues** (`quality-issues.html`) is the complete report.

The checks of the data are in [Reasoning](reasoning.md). Search engines are
asked not to list these pages. To publish a website without the chapter,
[omit it](#omitting-a-chapter); the reports of the other chapters stay.

## Quality issues per chapter

Each chapter with quality issues ends its sidebar with **Quality issues
(N)**, below a rule, linking that chapter's report, such as
`quality-issues-data.html`. A chapter without issues has no such item. An
issue belongs to the chapter of the page it concerns: the page of its
fragment, of its source file or of the subject it names. Issues about a
custom chapter's own declaration are that chapter's.

Issues that concern no page, such as a site-wide setting or a declaration
GraphArch could not accept, and issues about the repository facts are
listed in the **Repository** chapter's report: Repository describes the
project as a whole, so checks of the repository's own setup, such as its
`CODEOWNERS` or `.github/` configuration, belong there too. A site without
a Repository chapter lists them under Documentation.

The complete report, `quality-issues.html`, lists every issue of the build.
The [Quality](#quality) chapter links it, and the build's summary line names it, for a reviewer or a CI
log, and `documentation.nq` and the publication manifest retain every issue
as data.
