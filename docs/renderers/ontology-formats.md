---
title: Ontology formats
parent: Renderers
nav_order: 8
permalink: /renderers/ontology-formats/
grapharch:
  subject: urn:grapharch:docs:renderers:ontology-formats
---

# Ontology formats

Every ontology page of a website offers its ontology for download in every
RDF and OWL 2 syntax. The original file is published byte for byte. Each
other serialization is written beside it, in the page's own directory:

| Format | Extension | Media type |
| --- | --- | --- |
| Turtle | `.ttl` | `text/turtle` |
| RDF/XML | `.owl` and `.rdf` | `application/rdf+xml` |
| N-Triples | `.nt` | `application/n-triples` |
| N-Quads, for a source with named graphs | `.nq` | `application/n-quads` |
| JSON-LD | `.jsonld` | `application/ld+json` |
| OWL 2 Functional-Style Syntax | `.ofn` | `text/owl-functional` |
| OWL 2 Manchester Syntax | `.omn` | `text/owl-manchester` |
| OWL 2 XML Serialization | `.owx` | `application/owl+xml` |
| [OWL/JSON](https://legra-ai.github.io/owl-json-codec/spec/owl-json/), pretty form | `.owj` | `application/owl+json` |
| [OWL/JSON](https://legra-ai.github.io/owl-json-codec/spec/owl-json/), line form | `.owjl` | `application/owl+jsonl` |

A format whose file name is the original's is the original itself. The page
ends with a Downloads table that links each file with its media type, and
the page's head lists every file as a `<link rel="alternate">`. A
[host that negotiates content](../usage/static-hosting.md#rdf-files-and-content-negotiation)
can then serve the file that a request's `Accept` header names.

The Ontology Formats Renderer Suite (`grapharch-renderers-ontology-formats`)
writes the files through the Legra codecs. RDF syntaxes are re-encoded
statement by statement. The OWL 2 syntaxes meet RDF through
`owl-rdf-mapping`:

- An OWL original is mapped to RDF one axiom at a time.
- An RDF original is reverse-mapped as a whole document, with the
  declarations of every ontology on the website typing the entities a file
  only uses.
- OWL 2 types a property by its declaration. An RDF original that annotates
  itself or its terms with a property that nothing declares, such as
  `dct:license` or one of its own, has that property declared as an
  `owl:AnnotationProperty` in its OWL 2 formats. The page names the added
  declarations; the original and the RDF formats don't change. A property that
  any ontology of the website uses as an object or data property is left alone,
  for example one in a restriction or a key. So is a property used only on individuals, because
  the use could also be an assertion about them, unless a well-known vocabulary
  such as SKOS declares it as an annotation property.
- Without the help of a well-known vocabulary this is a guess, which OWL 2
  itself doesn't make. The quality report then names the property. To settle
  it, declare the property in the ontology.
- The locations an OWL/JSON original states for its imports are kept in the other
  OWL/JSON form, as written. A relative location is not adjusted to the
  published address. The other formats state only the import IRI.

The collector retains the original's text in the knowledge graph, so the
files are rebuilt from a restored graph without the source tree.

## Quality issues

| Code | When |
| --- | --- |
| `ontology-format-skipped` | One or more formats cannot hold the ontology and are left out. The issue names them all with the reason. For example, the source holds named graphs that Turtle cannot carry, the RDF is not an OWL 2 ontology document (the issue names each term used without a declaration), or an OWL construct has no RDF mapping. |
| `ontology-downloads-over-budget` | The website has more than 512 ontology pages; the pages beyond the first 512 publish no downloads. |
| `ontology-original-not-retained` | The original was not retained as UTF-8 text, so nothing is published beside the page. |

The next one is for information:

| Code | When |
| --- | --- |
| `undeclared-property-read-as-annotation` | The original describes its terms with properties that neither it, another ontology of the website nor a well-known vocabulary declares. The OWL 2 formats declare them as annotation properties. The issue names them. |

The first three issues are warnings. The page is always published.
