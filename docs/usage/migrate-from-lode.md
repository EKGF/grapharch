---
title: Migrate from LODE
parent: Usage
permalink: /usage/migrate-from-lode/
grapharch:
  subject: urn:grapharch:docs:topic:usage:migrate-from-lode
---

# Migrate from LODE

[LODE (Live OWL Documentation Environment)](https://github.com/opencitations/lode)
is a reference for turning OWL and SKOS into browsable, cross-linked HTML.
The current OpenCitations implementation is described by Valentina Pasqual,
Ahmadreza Nazari, and Silvio Peroni in their [Sci-K 2026 paper](https://ceur-ws.org/Vol-4291/paper1.pdf).
The [software citation](https://doi.org/10.5281/zenodo.21805185) covers the
OpenCitations releases.

## Publish the same RDF with GraphArch

[Install GraphArch](getting-started.md), then give it the ontology file you
previously passed to `lode build --file`:

```sh
grapharch build ./ontology.ttl --output ./published
```

Open `published/site/index.html`. GraphArch discovers documentable content
from the RDF declarations and retains a documentation knowledge graph alongside
the site. For a dedicated vocabulary reference, use the
[ontology family](ontology-families.md) or [SKOS taxonomy](skos-taxonomies.md)
workflow. A publication family can produce a specification, companion website,
and PDF from the same retained graph.

## Check what your LODE workflow uses

| LODE workflow | GraphArch today |
|---|---|
| Build from a local OWL or SKOS file with `--file` and `--read-as` | Pass the local RDF file to `grapharch build`. Select structured outputs with publication definitions. |
| Build from an ontology URL with `--url` | Save the RDF locally first. GraphArch's remote Git repository support serves a separate source workflow. |
| Choose the presentation language with `--lang` | Ontology references select English and untagged annotations. Check multilingual output before switching. |
| Include direct, transitive, or referenced-only imports | Supply the RDF modules explicitly as sources. External imports can remain links. |
| Publish a static site with a custom root filename, per-resource pages, and RDF serializations | GraphArch generates its own routes and graph artifacts. Check inbound links and required RDF downloads before changing the public site. |
| Preview a URL or an uploaded file in the hosted form, call `/extract`, or download a ZIP from `/build` | GraphArch uses a CLI publishing workflow. Existing HTTP integrations need a separate service. |

Review term definitions, links, and required annotations using your own
ontology before switching a public site. For the upstream command and endpoint
contracts, see the [LODE CLI reference](https://github.com/opencitations/lode/blob/main/docs/usage/cli.md)
and [LODE API reference](https://github.com/opencitations/lode/blob/main/docs/api/endpoints.md).
