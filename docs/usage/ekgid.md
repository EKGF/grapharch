---
title: EKGIDs
parent: Documentable Things
nav_order: 6
permalink: /usage/ekgid/
grapharch:
  subject: urn:grapharch:docs:topic:usage:ekgid
---

# Check and create EKGIDs

An **EKGID** identifies a use case, a story, a persona, an outcome or a data
element. It is a UUID URN of version 7 in lower case, and it is the subject of
the thing in RDF:

```turtle
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

<urn:uuid:01942b6e-7c1a-7f3e-9b52-4d8e6a10c3f7> a uc:UseCase ;
    rdfs:label "Loan Approval"@en .
```

The EKGF ontologies state the rule, with one shape for each of the five
classes; see the [EKGID guide](https://github.com/EKGF/ekg-ontologies/blob/main/docs/ekgid.md).
Stereotypes, ontologies, taxonomies, datasets and data products keep their own
IRI.

GraphArch only reads a repository. It checks the EKGIDs in every build and
prints a new one on request. It never writes one to a source file, and a build
never makes one: it would be another one in every build.

## Create an EKGID

```sh
grapharch ekgid
```

```text
urn:uuid:01a2cd9d-e5c3-7abb-842e-cec775efa858
```

Copy it to the source file as the subject of the new thing. Create it once and
never change it: titles, slugs, directories and publishers can change, the
EKGID stays.

`--count`, or `-n`, prints several, one on each line:

```sh
grapharch ekgid --count 3
```

An EKGID starts with the time it is made, in milliseconds, and the rest comes
from the random source of the operating system. Later ones sort after earlier
ones: always within one call, and between calls when the clock of the computer
does not go back. Nothing may depend on that order.

The command reads and writes no file, and needs no repository.

## What a build checks

Every build that makes a website checks each thing that a collected file states
to be a `use-case:UseCase`, `story:Story`, `persona:Persona`, `outcome:Outcome`
or `data-element:DataElement`, or to be of a class that a collected file states
to be a subclass of one of them. There are three kinds of issue, and each names
the file:

| Code | Meaning |
| --- | --- |
| `ekgid-missing` | the thing is a blank node, or an [authored page](use-case-trees.md#authored-use-case-pages) states no `ekgid` |
| `ekgid-wrong` | the identifier is no EKGID; the message says why |
| `ekgid-duplicate` | one EKGID identifies two things |

What makes an identifier wrong:

| Identifier | The message says |
| --- | --- |
| `https://example.org/id/loan-approval` | it is a web address, and an EKGID is a UUID URN |
| `urn:example:loan-approval` | it does not start with urn:uuid: |
| `urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e` | it is a UUID of version 4, and an EKGID is of version 7 |
| `urn:uuid:01942B6E-7C1A-7F3E-9B52-4D8E6A10C3F7` | it has capitals, and an EKGID is in lower case |
| `urn:uuid:01942b6e7c1a7f3e9b524d8e6a10c3f7` | what follows urn:uuid: is not a UUID of 8, 4, 4, 4 and 12 hexadecimal digits |
| `urn:uuid:01942b6e-7c1a-7f3e-cb52-4d8e6a10c3f7` | its fourth group starts with c, and that of an EKGID with 8, 9, a or b |

### One EKGID for two things

In RDF, two descriptions with the same subject are one thing, so a shape cannot
see that an EKGID was copied. GraphArch knows which file each statement comes
from, and reports an EKGID when:

- **two files define it.** A file defines a thing when it states its type, as
  in `<urn:uuid:…> a uc:UseCase`. A copy of a file that kept the EKGID of the
  original is found this way.
- **it is of two kinds**, such as a use case and a persona, also in one file.

So state the type of a thing in one file only. Other files can say more about
it and link to it without stating its type again.

The issue is reported for each of the files, and its message names them all:

```text
error: ekgid-duplicate: operations/customs/use-case.ttl: the EKGID
urn:uuid:01a2cd9d-e5c6-7bb7-994b-35224d56d890 identifies 2 things: a use case
in operations/berths/use-case.ttl and a use case in
operations/customs/use-case.ttl
```

## What an issue does to the build

All three are **errors**, not warnings, as the shapes of the EKGF ontologies
are violations.

| Command | Website | Exit status |
| --- | --- | --- |
| `grapharch build` | written in full, with a page for each thing, also for one with an issue | 0 |
| `grapharch build --strict` | the same | nonzero |
| `grapharch build --fail-fast` | not published | nonzero |

Each issue is in the [quality-issues report](quality-review.md) with its file,
and `grapharch build` prints it on standard error. A report lists up to 1,000
issues of each of the three kinds and counts the others.

No source file changes in any of these builds. To correct an issue, replace the
identifier yourself in every file that names it. A project can
[declare another severity](build-policy.md#declare-the-severity-of-an-issue-code)
for a code while it replaces its identifiers, for example:

```turtle
<urn:overlay> a ga:SiteOverlay ; ga:issueSeverity [
    ga:issueCode "ekgid-wrong" ; ga:issueLevel ga:Warning ] .
```
