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

An `.owl` file holds RDF/XML or OWL/XML: its first bytes decide whether this
collector or the [RDF File Collector](rdf-files.md) reads it. Directory and
repository discovery select all of these extensions.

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
| `owl-construct-not-mapped` | Warning | One axiom, or the annotations on an ontology annotation, has no RDF mapping; the rest of the ontology is kept. The first 256 are reported one by one, then a count. |

A configured source that does not parse fails collection instead, as an RDF
source does.

## Collect one file

```sh
grapharch publication collect --store output/kg \
  --project urn:example:project --collector urn:example:pizza \
  --kind owl --source pizza.ofn
```

The local implementation is `OwlFile`.
