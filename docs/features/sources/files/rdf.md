---
title: RDF files
parent: Collect existing sources
nav_order: 2
permalink: /features/sources/files/rdf/
grapharch:
  subject: urn:grapharch:docs:topic:features:sources:files:rdf
---

# Collect native RDF statements

RDF collection retains resource identities, annotations, relationships, and named
graph context. Documentation generators can then recognise
[documentable subjects](../../../documentable-things/README.md) and build
readable explanations from the supplied statements.

## File formats

GraphArch reads RDF through the open-source Legra codecs: `rdf-line-codec`
(N-Triples, N-Quads), `rdf-turtle-codec` (Turtle, TriG), `rdf-n3-codec`
(Notation3), `rdf-xml-codec` (RDF/XML), `rdf-jsonld-codec` (JSON-LD) and `rdf-rdfa-codec` (HTML+RDFa and
XHTML+RDFa). Each reader streams one statement at a time with bounded token,
depth and document sizes. Of a Notation3 document GraphArch reads plain RDF; a
document with variables or formulas (`{ … }`), such as rules, is an error.

Directory and repository discovery selects:

| Serialization | Extension |
| --- | --- |
| Turtle | `.ttl` |
| RDF/XML | `.rdf` |
| N-Triples | `.nt` |
| N-Quads | `.nq` |
| TriG | `.trig` |
| JSON-LD | `.jsonld` |
| Notation3 | `.n3` |

The extension selects the syntax, and the document's first bytes confirm it:
an `.rdf` file whose root element is `html` is read as RDFa. An explicitly
configured RDF file may also be `.owl` or `.xml` RDF/XML, `.json` JSON-LD with
an `@context`, or an HTML (`.html`, `.htm`) or XHTML (`.xhtml`) page with
RDFa; discovery does not scan HTML pages. An `.owl` file in an OWL 2
structural syntax (OWL/XML, Functional, Manchester or OWL/JSON) is not RDF and is
refused by the RDF file collector. JSON-LD remote contexts are never fetched.
XML catalogue files are not treated as RDF source files.

## Describe what the source actually says

GraphArch preserves supplied labels, definitions, rich descriptions, and
relationships. Source-aware reference generation exposes missing annotations
and competing values as [quality findings](../../quality-review.md). It does not
invent definitions or implicitly download external ontology imports.

Named classes, properties, individuals, shapes, schemes, and concepts retain
their RDF identities. Supported anonymous expressions and RDF collections are
rendered from retained statements, with explicit limits and cycle checks.
Unsupported expressions or malformed input are errors.

See [ontology-family publication](../../../usage/ontology-families.md) for source
selection and [SPARQL collection](../endpoints/sparql.md) for RDF supplied by a
service.
