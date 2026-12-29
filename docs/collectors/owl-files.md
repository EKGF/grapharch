---
title: OWL File
parent: Collectors
nav_order: 2
permalink: /collectors/owl-files/
grapharch:
  subject: urn:grapharch:docs:collectors:owl-files
---

# OWL File Collector

The OWL File Collector reads an ontology written in one of the OWL 2
structural syntaxes and adds it to the knowledge graph as RDF, so it is
documented exactly like the same ontology in Turtle or RDF/XML:

| Syntax | Extension | Media type |
| --- | --- | --- |
| [OWL 2 Functional-Style Syntax](https://www.w3.org/TR/owl2-syntax/) | `.ofn` | `text/owl-functional` |
| [OWL 2 Manchester Syntax](https://www.w3.org/TR/owl2-manchester-syntax/) | `.omn` | `text/owl-manchester` |
| [OWL 2 XML Serialization](https://www.w3.org/TR/owl2-xml-serialization/) | `.owx` | `application/owl+xml` |
| [OWL/JSON](https://legra-ai.github.io/owl-json-codec/spec/owl-json/), pretty form | `.owj` | `application/owl+json` |
| [OWL/JSON](https://legra-ai.github.io/owl-json-codec/spec/owl-json/), line form | `.owjl` | `application/owl+jsonl` |

OWL/JSON does not allow carriage returns outside strings. If Git converts line
endings on Windows, add `*.owj text eol=lf` and `*.owjl text eol=lf` to
`.gitattributes`.

An `.owl` file holds RDF/XML or OWL/XML: its first bytes decide whether this
collector or the [RDF File Collector](rdf-files.md) reads it. Directory and
repository discovery select all of these extensions. The first JSON value of an
OWL/JSON file, not its extension, decides which form it is read in.

An OWL/JSON import may state the locations its document can be fetched from.
The collector reads them but fetches nothing. The knowledge graph states only the
import IRI, so each import with locations is reported as a quality issue; the
retained original keeps them. An OWL/JSON document with named graphs is not
read, because its graphs would have to be merged.

In Manchester Syntax, `hasPart some Wheel` does not say whether `hasPart` is an
object or a data property. So the collector reads the file twice, and finds the
declarations of all properties first. The same file must declare each property
that such an expression uses, also one that an imported ontology declares;
otherwise the file is reported as invalid.

Protégé and ROBOT write some forms in Manchester Syntax that the W3C grammar does
not have. The collector reads them with the meaning that these tools give them,
and reports each place, because other tools can refuse the file:

| Form | Example |
| --- | --- |
| Commas between the properties of a key | `HasKey: registeredIn, registrationNumber` |
| A class expression instead of the name of a class | `Class: hasPart some Wheel` |
| An inverse property instead of the name of a property | `ObjectProperty: inverse (hasPart)` |
| Annotations before the name | `Class: Annotations: rdfs:comment "Draft" Wheel` |

The collector is part of the OWL Collector Suite (`grapharch-collectors-owl`)
and reads through the Legra OWL codecs. It streams the document one axiom at
a time and maps each axiom to RDF following the
[OWL 2 mapping to RDF graphs](https://www.w3.org/TR/owl2-mapping-to-rdf/),
so a large ontology is never held in memory whole. Blank nodes are scoped to
the axiom that introduces them and normalised for source isolation, as RDF
sources are.

## Quality issues

| Code | Severity | When |
| --- | --- | --- |
| `invalid-owl-file-skipped` | Error | A content file does not parse; it contributes nothing else. |
| `rdf-file-too-large` | Error | A content file has more than 8 MiB; it contributes nothing else. |
| `owl-construct-not-mapped` | Warning | One axiom, or the annotations on an ontology annotation, has no RDF mapping; the rest of the ontology is kept. The first 256 are reported one by one, then a count. |
| `owl-form-outside-grammar` | Info | A Manchester file has one of the four forms above at this line. Nothing is left out. The first 256 are reported one by one, then a count. |
| `owl-import-locations-dropped` | Info | An OWL/JSON import states locations. The import is kept; the message lists its locations. |

A configured source that does not parse fails collection instead, as an RDF
source does.

The local implementation is `OwlFile`.
