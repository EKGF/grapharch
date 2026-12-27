# OMG Commons Ontology Library

This showcase collects the published [OMG Commons Ontology Library](https://www.omg.org/spec/Commons):
`AboutCommons.rdf` and the 22 ontologies explicitly imported by the Commons 1.3
convenience ontology, plus the separately published mapping to OWL-Time,
covering names, identifiers, roles, organizations, collections, dates, quantities
and units, and other reusable patterns.

[`showcase.ttl`](showcase.ttl) declares every source as a `ga:rdfDocument` with its
`ga:format` media type, using OMG's versioned 1.3 URLs (each module's
`owl:versionIRI` date, for example
`https://www.omg.org/spec/Commons/20250801/AboutCommons.rdf`), so the edition does
not change when OMG publishes a later release.
[`project.ttl`](project.ttl) contains the publication settings, collection
membership, the native ontology namespace/prefix declarations, and the OMG
edition: house-style theme, cover, notices, preface, Annex A and release
metadata. The collection annotates `ga:collectionTerm "library"`, so its
overview, navigation, search and PDF use “library” consistently while retaining
the existing collection identity and membership.

## Pinned copies

`www.omg.org` refuses non-browser clients (HTTP 403), and OMG keeps the Commons
sources in a private repository, so builds cannot fetch the documents.
[`sources/`](sources/) holds a copy of each document, fetched from its URL on
2026-12-09 and kept byte-for-byte (`.gitattributes` disables line-ending
conversion). `showcase.ttl` records each copy as a `ga:copiedSource` with the
URL it was copied from (`ga:copiedFrom`) and its SHA-256 `ga:contentDigest`.

The RDF URL Collector reads a document's copy instead of the network once its
digest verifies; a copy that does not match its digest fails the showcase. The
document keeps its URL as its identity and base IRI, and the documentation KG
records the URL and the content revision, as it does for fetched documents.
External `owl:imports` are recorded, not fetched: the declared list is the
collection boundary.

The documents are MIT-licensed by the EDM Council (see each document's
`dct:license`). To refresh the copies, download each URL in a browser, replace
the file under `sources/<version date>/`, and update its digest.

## The OMG edition

The PDF follows the layout of the formal Commons 1.3 specification
(formal/26-06-05). OMG's typography, table colours, page numbering, contents and
annex conventions are values of the consumer theme `omg:theme` in `project.ttl`;
the GraphArch engine contains no OMG-specific code. The cover shows the OMG logo,
the date, the title, "Version 1.3", the document number and the normative
reference. Its Edition row states that this is a GraphArch rendering of the
Commons 1.3 formal specification. The HTML reference and the PDF share the
profile; the PDF omits the library overview, the documentation coverage and
quality appendices, the provenance appendix, the diagram notes and the per-term
class diagrams. The HTML reference keeps those diagrams; the theme draws them in
the ODM notation colours of OMG ontology specifications.

- The logo is OMG's own
  <https://www.omg.org/images/logos/OMG-logo-web-sm.svg>, embedded unmodified
  as an SVG data URI, SHA-256
  `16869bd64078bd6068bb5fa3e029ed7faff201a91c3c9a79831708dca931dae0`
  (retrieved 2026-11-12).
- The copyright holders, the terms and conditions, the issue reporting
  procedure, the preface and Annex A are transcribed from the formal/26-06-05
  PDF, <https://www.omg.org/spec/Commons/1.3/PDF>. The boilerplate is the same
  as the OMG specification template, mdsa-omg-core at 7e9dbce,
  `Specification_Template.tex`.
- The 24 overview figures in [`figures/`](figures) are OMG's UML diagrams from
  the formal/26-06-05 PDF, rendered at 200 dpi, cropped to the drawing and
  reduced to 128 colours. Each is a `ga:Figure` of its ontology, with OMG's
  caption and order; the PDF numbers them Figure 1 to 24 as OMG does.
- The publication date, 2026-03-24, is the creation date of that PDF.

- Clauses 1 to 7 (Scope, Conformance, References, Terms and Definitions,
  Symbols, Additional Information, Architecture) and Annex B (Examples,
  informative) are Markdown fragments in `project.ttl`, transcribed from
  the formal/26-06-05 PDF. Their tables, lists, footnotes and code listings are
  OMG's; line breaks that PDF extraction inserted into URLs are removed.
  Footnotes and figures are numbered by GraphArch, so Annex B's footnotes
  follow on from clause 1 rather than restarting at OMG's 10. Figure 25,
  [`figures/figure-25-product-composition.png`](figures/figure-25-product-composition.png),
  is the image embedded in that PDF, flattened onto white, SHA-256
  `e00898abed13db003f2f14b5929542173ad7e9a4006f6ed202f0f6a5ae2200fb`.
  The ontologies are clause 8, as in the formal specification.

The gallery runs it automatically. To verify this example independently against
the current OMG sources:

```sh
cargo nextest run --test publishing --run-ignored only --no-capture -E 'test(commons_showcase::live_commons_showcase_from_restored_kg)'
```

This acceptance run exports and restores the KG before rendering HTML and PDF in
`output/commons-review/specification/`. An offline HTTP regression separately
checks that rendering succeeds after the source directory and HTTP server are
removed. The generated KG can be inspected at
`output/commons-review/documentation.nq`.

## Acceptance against the formal specification

`tests/publishing/commons_acceptance.rs` compares this edition with OMG's formal/26-06-05 PDF. The test fetches that PDF from <https://www.omg.org/spec/Commons/1.3/PDF> and pins it by SHA-256. It checks:

- cover text and type
- page size, text margin and footer position
- clauses, subclauses and ontology chapters
- the contents title
- numbered figure and table captions
- prose and heading typography
- fonts
- running footers
- front-matter length and page count
- the terms documented in clause 8

It also renders ten corresponding pages side by side. It writes `output/commons-acceptance/report.md` and `output/commons-acceptance/pages/*.png`. A criterion the edition does not meet yet stays in the test's `OPEN` list, with the work or decision that will meet it. When a criterion is met, the test fails until that entry is removed.

```sh
cargo nextest run --test publishing --run-ignored only --no-capture -E 'test(commons_acceptance::)'
```
