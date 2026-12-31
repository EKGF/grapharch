---
title: Original File
parent: Collectors
nav_order: 19
permalink: /collectors/original-files/
grapharch:
  subject: urn:grapharch:docs:collectors:original-files
---

# Original File Collector

The Original File Collector keeps the bytes of a file exactly as they are in
the repository. Other collectors read what a file means: its statements, its
text with normalised line endings, its picture. This one keeps the file itself,
so that a later build step can hand it out unchanged after the source tree is
gone. Nothing is published from it yet: it is the first part of
[use case packages](../usage/use-case-trees.md#every-file-is-kept-byte-for-byte).

## What it keeps

Every file in the directory tree of a
[use case](../usage/use-case-trees.md), whatever its kind, and every other
file that the use cases claim:

```text
use-cases/
  berths/
    use-case.ttl     <- read as RDF, and kept as it is (CRLF stays CRLF)
    README.md        <- shown on the page, and kept as it is
    capacity.xlsx    <- only kept
    samples/
      berths.csv     <- kept, and also a dataset of the Data chapter
      quay.png       <- kept
    .env             <- hidden: never read
    _drafts/         <- starts with _: never read
```

A file is left out when its name, or the name of a directory above it, starts
with `.` or `_`, when Git ignores it (`.gitignore`, `.git/info/exclude`, the
global excludes file), when `.ignore` or `.grapharchignore` names it, when the
project excludes it with `ga:excludeSourcePath` or `ga:excludeSourcePattern`,
and when it is in a directory that
[source discovery](repositories.md) skips by default, such as `node_modules/`.
A symbolic link is never followed. A repository without use cases is not
searched for these files at all.

GraphArch only reads the repository. It never writes into the source tree.

## What the graph holds

The bytes belong to the one `ga:SourceFile` that every collector of the file
describes. This collector adds the version it read:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:grapharch:file:…> ga:filePath "use-cases/berths/capacity.xlsx" ;
    ga:fileVersion <urn:grapharch:file-version:…> .

<urn:grapharch:file-version:…> a ga:SourceFileVersion ;
    ga:contentDigest "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08" ;
    ga:contentSize 20480 ;
    ga:chunk <urn:grapharch:original-file-chunk:…> .

<urn:grapharch:original-file-chunk:…> ga:order 0 ;
    ga:base64 "UEsDBBQABgAI…" .
```

`ga:contentDigest` is the SHA-256 of the bytes and `ga:contentSize` their
number. Each chunk holds 48 KiB, so a file is read and written one chunk at a
time and never held in memory as a whole. Whatever restores a file checks the
size and the digest. An exported `documentation.nq` holds these chunks too:
publish it only where the files themselves may be read.

## Limits

| Limit | Value | Above it |
| --- | --- | --- |
| One file | 16 MiB | The bytes are not kept. The file has a `ga:omittedContentSize` with its size, and the build reports `original-file-too-large` |
| All files of one build | 512 MiB | The files beyond it, in the order of their paths, are not kept. Each has a `ga:omittedContentSize`, and the build reports `original-file-without-room` |

Both are warnings: the website is complete, and the quality report names each
file that is left out.
