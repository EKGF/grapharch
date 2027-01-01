---
title: Build policy
parent: Usage
nav_order: 12
permalink: /usage/build-policy/
grapharch:
  subject: urn:grapharch:docs:topic:build-policy
---

# Choose what errors do to a build

GraphArch mostly runs in CI, where people want a site to look at, with or
without problems. A content or source error therefore does not stop a build. It
becomes a typed **quality issue**, the affected item is skipped or published
with a fallback, and the website, its PDFs and the quality-issues report are
always written.

Each issue has a stable code, a severity, the source file and line where known,
an explanation that names the fallback, and a suggested fix. The publication
manifest lists them, and `documentation.nq` records them the way other
data-quality tools do: each publication job generates one SHACL
`sh:ValidationReport` with one `sh:ValidationResult` per issue, giving its
`sh:resultSeverity` (`sh:Info`, `sh:Warning` or `sh:Violation`), the
`sh:focusNode` it is about, its `sh:resultMessage` and its kind as
`sh:sourceConstraintComponent`. GraphArch adds `ga:sourceFile`,
`ga:sourceLine` and `ga:suggestedFix` to the result. Every kind is an
`ekg-data-quality:IssueKind` defined in
[`issue-kinds.ttl`](https://ekgf.org/grapharch/data/ontologies/grapharch-issue-kinds/), with a label, an
explanation and its code as `skos:notation`: the code
`use-case-unknown-parent`, for example, is the kind `ga:UseCaseUnknownParent`.
Each kind is a member of one `ekg-data-quality:IssueGroup`, such as
`ga:UseCases` or `ga:PublicationLimits`, so a report can be summed up by group.
The documented revision points to the report's graph with
`dqv:hasQualityMetadata`, and the report names the job that generated it with
`prov:wasGeneratedBy`.

## The three modes

| Mode | Command | Output | Exit status |
| --- | --- | --- | --- |
| Lenient (default) | `grapharch build` | Always written | 0 |
| Strict | `grapharch build --strict` or `--strict=warning` | Always written | Nonzero when an issue is at or above the threshold |
| Fail fast | `grapharch build --fail-fast` | Not published | Nonzero at the first warning or error |

**Lenient** prints a short summary on standard error: each kind of issue with its
count and a few examples, errors first, and then the total with the path of the
report. For example:

```text
error: unresolved-reference: guide.md:12: no page has the address harbour.md
warning: missing-source-label: 214 issues, for example
  berths.ttl:3: ex:Berth has no label
  berths.ttl:9: ex:Quay has no label
  berths.ttl:15: ex:Crane has no label
215 quality issue(s); see /work/.grapharch/output/site/quality-issues.html; --verbose lists every issue
```

`--verbose` prints every issue in full, with GraphArch's own log messages.

No RDF file ends a lenient build, however unusual its statements are. A blank
node that leads back to itself is shown once and marked where it would repeat
(`rdf-cyclic-value`, a warning). A list with a missing or extra `rdf:first` or
`rdf:rest` is shown up to the broken cell, followed by the statements of that
cell (`rdf-malformed-list`). A label, title, comment, message or query that is
a resource instead of text is shown with the other facts of the term
(`rdf-value-not-text`). A value typed as a date that is not a date is shown as
it is written (`rdf-unreadable-date`). An ontology's namespace declaration that
cannot be used is left out (`invalid-namespace-declaration`).

A `ga:slug` or `ga:filePermalink` with a wrong value ends the build when it
stands in the project's own definitions: the files in `.grapharch/`, those they
name with `ga:definitions`, and the file named on the command line. In any other
RDF file, such as a copy of another project's ontology, the value is not used
and GraphArch reports `unusable-grapharch-hint`.

The same holds for a resource of a GraphArch class, or of your own subclass of
one, that is incomplete or has a wrong value, such as a `ga:Placement` without a
`ga:component`. In the project's own definitions it ends the build. In any other
RDF file it does not count as a resource of that class, the rest of the file is
used, and GraphArch reports `unusable-grapharch-resource` with the reason. Only
GraphArch itself makes a `ga:BinaryAsset`, `ga:TextAsset` or
`ga:FletcherDiagram`, so one in such a file is never used. One in the project's own
definitions ends the build unless they, or a collector they name, state all that
GraphArch needs to publish it.

The message about a mistake in the project's own definitions starts with the file
and the line. It names the setting, says what it is for, and says what to write
instead:

```text
.grapharch/grapharch.ttl:12: the ga:Placement "Quay" (<urn:harbour:quay>) has no
ga:order, which says where it comes among the others. Add it, for example
`ga:order 10`
```

When two values compete, the message has the file and line of each. A file in
JSON-LD or RDFa has a line number only when it is certain.

This does not depend on how the website is configured. Data stays data with a
`ga:Project`, with a `ga:SiteOverlay` and without either, and so does what a
collector of the project reads from a file, a URL, a Git repository or a SPARQL
endpoint. A GraphArch term that this release does not know is left out of such
data in the same way, and reported as `unknown-grapharch-term`. A `ga:Project` with a
website target finds only Turtle files by itself; name a file in another format
with a collector.

**Strict** runs the full build first, so the output and report of a failed strict
build are still available to inspect. `--strict` fails on errors;
`--strict=warning` also fails on warnings. It prints up to ten examples of each
kind that fails the build, and its last line counts those kinds.

**Fail fast** stops at the first issue that is at least a warning, as builds did
before issues existed. Informational review findings, such as competing source
annotations, never stop a build. Two titles of one ontology in one language are a
`text-stated-twice` warning, because the publication shows only one of them.

A project can declare [several targets](publication-families.md#build-every-target).
One that cannot be built at all is more than an issue: the exit status is nonzero
in every mode. A lenient build still publishes the other targets; a strict or
fail-fast build stops at the target that failed.

`--strict` and `--fail-fast` are global and exclusive. They apply to
`grapharch build` and `grapharch serve`.

## What happens to the previous output

Every generation is staged and promoted atomically. A lenient or strict build
always promotes a complete generation, with every fallback applied, so the
newest site and its report are there to inspect. A strict build that fails
therefore replaces the previous output in its output directory; gate any
deployment of that directory on the exit status, or build into a separate
directory. A run that stops, with `--fail-fast` or an always-fatal error, never
replaces the previous complete output.

Security checks are never relaxed: unsafe raw HTML and images that fail
validation are dropped with an issue, never published.

## Severities

| Severity | Meaning | Examples |
| --- | --- | --- |
| `error` | Content was skipped or is wrong | Unresolved links and anchors, an image that failed validation, a disallowed remote image, an RDF content file that could not be parsed (skipped) |
| `warning` | Content was published with a fallback | A heading that skips a level, raw HTML, an SVG style that references an external resource, a prefix bound to several namespaces (shown in full), an undeclared GraphArch term in content, an unreadable package manifest or CI workflow |
| `info` | A review finding | Competing source annotations, a missing label or description, a link to a source item that has no page, an unreachable or offline forge |

## Builds without a network

`grapharch build --offline` and `grapharch serve --offline` make no network
request at all.
They use what earlier builds kept of remote images, RDF documents, Git
repositories, people and forges. Whatever is missing is reported as
an issue, and the rest is published. Run the build once without `--offline` to
fill the cache.

## Files that cannot be read

A file that its collector cannot read, because it is damaged, too large or not
what its name says, costs only itself. It is left out with a `collection-failed`
error that names the file and the cause, and everything else is published. A
menu that names the page of such a file goes on without it, which a
`menu-page-left-out` warning reports. A list of the pages takes the place of a
home page that cannot be read. A menu that names a file that does not
exist is a mistake in the configuration, which ends the build.

What the publication cannot do without still ends the build in every mode: the
configuration of the site, publication definitions, the pages of an authored
use-case catalogue and the records of credited people.

## Large RDF files

A large RDF file never stops a lenient build. GraphArch keeps its memory use
bounded, so one page, one subject and one file each have a limit. What exceeds a
limit is left out, counted, and reported as an `error` issue that names the file
or subject and the limit; the rest of the file and of the site is published.

| Code | Limit | What is still published |
| --- | --- | --- |
| `rdf-file-too-large` | An RDF or OWL file has at most 8 MiB | A data file's page keeps its metadata and counts its statements, classes and predicates; none of its subjects are documented |
| `rdf-page-too-many-subjects` | A page documents at most 1,024 subjects. The terms of a file follow on as many pages as they need; its instances have one page | Every term, the first instances, and the exact number of the others |
| `rdf-page-too-large` | A page holds at most 1 MiB of Markdown | Every term, the instances that fit, and the exact number of the others |
| `rdf-pages-too-large` | All pages of one site together hold at most 192 MiB of Markdown in 131,072 parts, of which each subject is one. The pages of things give room first | Every other page, and the subjects of the files that come first in path order; every later file's page counts the subjects it leaves out |
| `rdf-subjects-not-linked` | Links lead to at most 196,608 subjects of RDF files | Every page; other subjects are named by their IRI, without a link |
| `rdf-terms-not-listed` (a `warning`) | The list of terms on the page of a large file holds at most 8,192 terms and less than 1 MiB of Markdown | Every term, on the pages beneath the file's page; only the addresses of the unlisted terms on the file's page do not lead on |
| `things-without-pages` | A website has at most 34,816 pages, of which those of authors, code and use cases have their room first; and the pages of things have room for 2 KiB of Markdown each, or all of it when it is less | The pages of the things of all other classes. The classes with the most things have none: the issue names them with their numbers of things. Their files' pages document the things that fit, and an `rdf-page-too-large` or `rdf-page-too-many-subjects` issue for each other file gives the exact number of those that do not. When it is Markdown that has no room, the pages of the files only count these things |
| `thing-pages-shortened` | The pages of all things together hold at most three quarters of the Markdown that the pages of RDF files leave, and less when the rest of the website needs more: 144 MiB on a website whose files need little | Every page, with labels, types and definitions first, and the number of the facts left out |
| `thing-addresses-left-out` (a `warning`) | At most 65,536 addresses beneath `/iri/`, each of at most 200 bytes | Every page at its own address; links within the website still lead there |
| `rdf-subject-too-many-facts` | A subject shows at most 4,096 facts, with blank nodes nested at most 24 deep, and 256 KiB of Markdown | Its labels, types and definitions first, then as many other facts as fit, the exact number of those left out, and the names of the sections left out, such as its diagrams or related terms. The page of a thing shows the thing's own facts first, and what refers to it in the room that is left |
| `pdf-too-large` | A PDF has at most 128 MiB, compiled from at most 16 MiB of Typst source, because compiling more takes too much memory | The pages, without a PDF and without links to one |
| `references-not-recorded` (a `warning`) | `references.nq` records at most 262,144 references of a website | Every page and every link; the other links have no record, and a broken one is still reported |
| `search-pages-over-budget` | The search index holds at most 32 MiB | Every page; search finds only those whose title fits. The issue says how many it does not find |
| `too-many-source-files` | Discovery selects at most 16,384 source files, or the number `--max-sources` or `ga:maxDiscoveredSources` gives | The files that define the website, the files of the root folder, and the others that come first in path order; the issue counts the files left out and names the directories with most of them |
| `website-too-many-pages` | A website has at most 16,384 authored pages and 34,816 pages in all | The pages of the root folder, and the others that come first in path order; the issue names the first page left out and counts them all |
| `search-things-over-budget` (an `info`) | The search index holds at most 32 MiB; the pages of things give room first | Every page; search finds these things by name, class and identifiers, and does not find the rest of their text |
| `search-text-over-budget` | The search index holds at most 32 MiB | Every page; search finds the pages whose text does not fit by their title only |

When the terms of a file, such as an ontology with thousands of classes, do not
fit on one page, the file's page keeps its address, its description and its
metadata, and lists every term. The terms follow on pages beneath it, such as
`terms-1/` and `terms-2/`. The lasting address of a term is its anchor on the
file's page, such as `#term:Berth`: a new term can move others to the next page,
and that address still leads to them.

A link to a subject that is not shown leads to the section of its file's page
that counts the subjects left out. The limits of one page leave out only things
without [a page of their own](chapters.md#a-page-for-every-thing): those that
`ga:omitOutput` leaves out, or that the website has no room for. To
leave a file out, use `ga:excludeSourcePath` or `ga:excludeSourcePattern` on the
[site overlay](site-overlays.md).

A class diagram counts on its page as its drawing. The model it was drawn from is
stored beside it for the PDF and for links: a page stores at most 4 MiB, and the
limit for all pages together counts all of it.

The rest of the site takes its room first: a file's page gives up its last
subjects for the page's own metadata, and never the other way round. A review
warning is left out of a page that has no room for it; the quality report lists
it as well.

A website is published without a PDF that is too large. A target that publishes
only a PDF has nothing else to publish, so there the same limits stop the build;
select a smaller scope for that target, or publish the scope as a website.

A configuration file above 8 MiB still stops the build.

## Declare the severity of an issue code

An upstream vocabulary can produce many issues of one code, such as terms
without an English description. A project, or the site overlay (or profile) of
its publication, declares the severity every issue of a code gets:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:example:overlay> a ga:SiteOverlay ;
    ga:issueSeverity [
        ga:issueCode "missing-source-definition" ;
        ga:issueLevel ga:Info ] .
```

`ga:issueLevel` is `ga:Info`, `ga:Warning` or `ga:Error`; the profile's setting
wins over the project's. The declared severity applies to every issue of the
code: in the report, the KG, `--strict` and `--fail-fast`.

The findings of [the full run](reasoning.md#the-full-run) over the RDF sources have codes
too, such as `shacl:MinCountConstraintComponent`. A contradiction or a broken
shape is an error, so it fails `--strict`; give its code another level to
publish anyway.

An empty or whitespace-only literal, such as `rdfs:comment ""@en`, is no text:
GraphArch reads it as absent, so it counts as a missing label or description.

## Where issues appear

- Each **chapter's report** lists the issues of that chapter's pages,
  grouped by code, with their location and suggested fix. The chapter's
  sidebar ends with *Quality issues (N)*, linking it; a chapter without
  issues has neither. Issues of no page go to the Repository chapter; see
  [quality issues per chapter](chapters.md#quality-issues-per-chapter).
- The **[Quality chapter](chapters.md#quality)** counts the issues, says what was
  checked, and has a page for each kind of issue.
- The **complete report** (`quality-issues.html`) lists every issue. The Quality
  chapter links it, and the build's summary line names it. A clean build has no
  report.
- `documentation.nq` records each issue as RDF, so issues can be queried beside
  the content they concern.

## Always fatal

Some failures leave no meaningful output, so every mode stops with an error:

- the output directory cannot be written, or the disk is full;
- the top-level configuration cannot be parsed, leaving no build plan
  (`.grapharch/grapharch.ttl`, `project.ttl`, publication definitions, `mkdocs.yml`);
- an external tool required for a requested output is missing and has no
  fallback;
- an internal invariant is violated. Such defects remain panics or internal
  errors and should be reported as GraphArch bugs.

## Use it in CI

Publish with the default lenient build, so every pull request gets a site to
review, and enforce quality in a separate gate job:

```yaml
jobs:
  site:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: EKGF/grapharch/.github/actions/grapharch@latest
        id: grapharch
        with:
          mode: install
      - run: ${{ steps.grapharch.outputs.binary-path }} build . --output output
      # Upload output/site as the preview.

  quality-gate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: EKGF/grapharch/.github/actions/grapharch@latest
        id: grapharch
        with:
          mode: install
      - run: ${{ steps.grapharch.outputs.binary-path }} build --strict .
```

Name the output directory as shown. The default, `.grapharch/output/`, is a
hidden directory, and `actions/upload-artifact` skips those unless its
`include-hidden-files` input is `true`.

The gate fails on errors such as broken links while the preview stays
available. Use `--strict=warning` once a project has cleared its warnings, and
`--fail-fast` for quick local feedback.
