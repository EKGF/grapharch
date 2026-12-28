---
title: SPARQL Endpoint
parent: Collectors
nav_order: 6
permalink: /collectors/sparql-endpoints/
grapharch:
  subject: urn:grapharch:docs:collectors:sparql-endpoints
---

# SPARQL Endpoint Collector

One endpoint collector runs one explicitly configured `CONSTRUCT` or `DESCRIBE`
request and retains the returned RDF with a source-result revision. It is a
collection source, independently of where GraphArch stores its documentation KG.
A SPARQL `SELECT` result table is not supported as a generic record-to-document
adapter.

## What it documents

Returned assertions support the same [ontology resources](../documentable-things/ontologies.md),
[SHACL shapes](../documentable-things/shacl-shapes.md),
[SKOS vocabularies](../usage/skos-taxonomies.md), and
[EKGF use cases](../usage/use-case-trees.md) as RDF-file input. The response must
actually contain their defining types and relationships.

## Configure it in a project

Save the query in a file, such as `queries/vocabulary.rq`, and add the endpoint
to the project in the website's definitions:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:example:docs> ga:collector <urn:example:vocabulary-query> .

<urn:example:vocabulary-query> a ga:CollectorUse ;
    ga:collectorType ga:SparqlEndpointCollector ;
    ga:source "https://data.example.org/sparql" ;
    ga:sourcePath "queries/vocabulary.rq" .
```

The query must be a `CONSTRUCT` or `DESCRIBE` query of at most 64 KiB. Choose
graphs with `FROM` or `GRAPH` in the query.

- An endpoint can ask for a login. It belongs in the environment of the build or
  in a `.env` file, not in the definitions. See
  [Log in to an endpoint](../usage/sparql-endpoints.md#log-in-to-an-endpoint).
- An RDF/XML answer is read in the `charset` of its `Content-Type`, or else in
  the encoding of its XML declaration. A byte order mark comes before both. The
  other RDF syntaxes are always UTF-8.
- An endpoint that does not answer, or a build with `--offline`, does not end the
  build: the source is left out and reported as a quality issue. With `--strict`,
  the build fails.

## Requests

Use one collector for each query. Requests have explicit
size and time limits; the response content type identifies the RDF serialization.
Separate queries do not promise one atomic source-endpoint snapshot.

The adapter is `SparqlEndpointSource`. For authenticated requests, protocol graph
parameters, several concurrent family sources, and the separate writable-KG
contract, see [SPARQL endpoints](../usage/sparql-endpoints.md).
