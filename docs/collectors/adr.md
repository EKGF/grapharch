---
title: Architecture Decision Records
parent: Collectors
nav_order: 17
permalink: /collectors/adr/
grapharch:
  subject: urn:grapharch:docs:collectors:adr
---

# Architecture decision records

The ADR collector finds numbered [authored Markdown](../documentable-things/authored-documentation.md)
decision records and groups them under **Documentation → ADRs**. It preserves
each page's content and URL. The group and its links are retained in the
documentation graph.

The collector runs automatically for website builds. For example:

```text
docs/adr/0001-storage.md
docs/architecture/decisions/0002-api.md
notes/adr-0003-network.md
```

The collector recognises `adr-` or `adr_` before the decision number anywhere
in the documentation tree. A numeric filename also qualifies in an `adr`,
`adrs`, or `architecture-decision-records` directory, or in a `decisions`
directory beneath `docs`, `doc`, or `architecture`. Directory and file
prefixes are matched without regard to case.

An authored ADR index at `/adrs/` serves as the group landing page. Otherwise
GraphArch creates an index there. A page with an explicitly authored parent
keeps its navigation placement and appears in the generated index.
