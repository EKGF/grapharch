---
title: Data, Schema and API Files
parent: Collectors
nav_order: 8
permalink: /collectors/data-files/
grapharch:
  subject: urn:grapharch:docs:collectors:data-files
---

# Data, Schema and API Files

A build without configuration documents the data files, data schemas and APIs it
finds in a repository. Configure a collector for one file when a website has its
own definitions, or to add a file that lies outside its content.

## Choose the collector

| `ga:collectorType` | File | What it adds |
|---|---|---|
| `ga:DataFileCollector` | CSV, TSV, Excel, ODS, Parquet, Avro, ORC, JSON, JSON Lines, XML or RDF | A dataset distribution with its format, its kind (such as CloudFormation or Tables), size and digest, and for most formats a preview of its structure |
| `ga:DataSchemaFileCollector` | JSON Schema, Avro, Protobuf, GraphQL, XSD, SQL, dbt or Prisma | The types and fields the file declares |
| `ga:ApiFileCollector` | An OpenAPI document, or Rust or Python source code | The operations of an HTTP API |
| `ga:TabularFileCollector` | CSV or TSV | The columns and the provenance of the table, as statements in the documentation graph |

## Example

Add the collectors to the project in the website's definitions:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .

<urn:example:docs> ga:collector <urn:example:berth-schema>, <urn:example:tides> .

<urn:example:berth-schema> a ga:CollectorUse ;
    ga:collectorType ga:DataSchemaFileCollector ;
    ga:source "schemas/berth.schema.json" .

<urn:example:tides> a ga:CollectorUse ;
    ga:collectorType ga:TabularFileCollector ;
    ga:source "data/tides.csv" ;
    dct:source <https://data.example.org/tides.csv> .
```

`ga:source` is a path relative to the project's root, without `..`. For a table,
`dct:source` is optional and names where the file was published.

A file that the collector does not support ends the build with an error that
names the file.
