---
title: Inspect the documentation graph
parent: Usage
nav_order: 13
permalink: /usage/inspect-the-graph/
grapharch:
  subject: urn:grapharch:docs:topic:usage:inspect-the-graph
---

# Inspect the documentation graph

Every build writes its documentation graph, with everything it collected,
inferred and planned, beside the website: `.grapharch/output/documentation.nq`,
or `documentation.nq` in the directory you gave with `--output`.

## Ask a question

Write a SPARQL `SELECT` query to a file, such as `packages.rq`:

```sparql
PREFIX ga: <https://ekgf.org/ontology/grapharch#>
SELECT DISTINCT ?package WHERE {
  GRAPH ?graph { ?package a ga:CodePackage }
}
```

Then run it in the directory that you built:

```sh
grapharch query packages.rq
```

Each solution is one line. To read the graph of another build, name it:

```sh
grapharch query packages.rq output/documentation.nq
```

## Give it to an AI assistant

`grapharch mcp` serves the same graph, read-only, to a client of the Model
Context Protocol (MCP). Let the client start it as a stdio server, in the
directory that you built or with the graph as its argument:

```sh
grapharch mcp /path/to/your-repo/.grapharch/output/documentation.nq
```

Call `list_packages` to find package IRIs, then `describe_subject` to inspect
the recorded statements about one IRI. Results indicate truncation. The server
reads the graph when it starts; restart it after a new build. It offers no
writes and no arbitrary queries.
