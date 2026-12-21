# grapharch-collectors-owl

GraphArch OWL Collector Suite: OWL 2 Functional-Style, Manchester, OWL/XML and OWL/JSON files mapped to RDF.

This crate is the **OWL Collector Suite** of [GraphArch](https://github.com/ekgf/grapharch), published as a separate suite of the `grapharch` workspace. It reads OWL 2 structural syntaxes through the Legra codecs (`owl-functional-codec`, `owl-manchester-codec`, `owl-xml-codec`, `owl-json-codec`) and maps each axiom to RDF through `owl-rdf-mapping`, so an ontology written in any OWL syntax feeds the same knowledge graph as its RDF serializations. It is an internal building block of the `grapharch` CLI; its API follows the workspace version and carries no stability promise of its own.
