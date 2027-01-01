---
title: Quality review
parent: Usage
nav_order: 12
permalink: /usage/quality-review/
grapharch:
  subject: urn:grapharch:docs:topic:quality-review
---

# Review source quality

GraphArch preserves RDF statements even when sources describe the same resource
differently. Multiple labels or definitions are not automatically RDF errors.
They can represent alternative names, editorial disagreements, or different
perspectives that deserve review.

Publication planning identifies distinct values for the same resource,
annotation predicate, language tag, and datatype. It checks labels, preferred
labels, titles, definitions, descriptions, and Markdown descriptions. A French
translation alongside an English label does not trigger this finding. Repeated
identical statements from several sources do not trigger it either.

A finding retains every competing value and its source. Git sources identify
the exact commit and file. The KG stores these as SHACL validation results at
`sh:Warning`, with their fragments, the affected resource as `sh:focusNode`,
source provenance and the observed revision. Existing documentor warnings, including missing
labels and definitions, are retained with their immutable documentation
contribution and included in the same report.

## Contradictions and broken shapes

Every build also [reasons over all RDF sources](reasoning.md#the-full-run) and
checks them against the SHACL shapes among them. A contradiction, an invalid
literal or a value that breaks a shape becomes a quality issue with its file and
line. Unlike review findings, these can be errors, which fail `--strict`.

## What reviewers see

An affected Markdown resource description receives a warning callout containing
the competing statements. Specifications and PDFs include **Quality issues** as
a separate numbered appendix. If Acknowledgements is appendix A, the quality
report becomes appendix B and has its own entry in the contents.

The report groups findings by warning type, such as **No description found**,
and lists the affected resources underneath each heading. For
competing annotations, each resource also retains the alternative statements
and their sources. This lets reviewers address one kind of issue across the
publication without reading the same warning repeatedly.

Missing-annotation warnings refer to the collected annotations selected for that
resource, not to one unspecified file. For example: **No English or
language-neutral label or description found in the collected sources.** A label
without a language tag is accepted, as is an English label. A Dutch-only label
does not satisfy an English publication. Missing labels and descriptions remain
separate machine-readable diagnostic codes. These findings do not mean the RDF is invalid.

Only the project's own terms can miss a label or description. GraphArch reports
none for a term of a well-known vocabulary, such as Dublin Core, or of an
imported ontology, when no collected file declares that ontology. Its own
publisher describes such a term. It reports none for a resource identified only
by a `urn:uuid:` either.

Source references recognise `rdfs:label`, `skos:prefLabel`, and `sh:name` as
names; `dct:title` or the older `dc:title` supplies a name when no label is
available. Preferred SKOS labels take precedence over general labels. Plain
source descriptions can use `dct:description`, `dc:description`, `sh:description`,
`skos:definition`, `prov:definition`, or `rdfs:comment`; the EKGF
`markdownDescription` annotation supplies rich explanatory documentation.
Prefix spellings such as `dct:` and `dcterms:` make no difference when they
expand to the same predicate IRI.

Companion websites provide a separate report linked from their footers.
Paginated specifications link to the report on their overview page. Rich
descriptions and different versions of the truth are all retained; GraphArch
does not choose one as the truth.

A publication renders the findings pinned to its plan. Exporting the KG,
removing the source files, and rendering the restored graph retains the report.
A later source edit cannot change an earlier publication's findings.

The website's [Quality chapter](chapters.md#quality) shows the findings by kind,
beside everything else that was found.

Warnings are only in these reports. Pages have none, because they are for the
authors of the documentation and not for its readers.

## Use the report in CI

Review findings are informational quality issues. They appear in the
publication manifest as well as the KG, and publications with issues are
recorded as `published-with-warnings` or `published-with-errors`. `grapharch build`
reports every issue on standard error, prints a one-line summary with the report
path, and lets the [build policy](build-policy.md) decide the exit status. Review
findings, such as competing annotations, never fail `--strict` or stop
`--fail-fast`.

Teams can review the report on each CI publication and resolve disagreements in
the source repositories. If several perspectives are intentional, the report
keeps them visible. Consumers that enforce stricter editorial rules can inspect
the manifest's diagnostic codes and severities in their own CI policy.

An issue about the [EKGID](ekgid.md) of a use case, story, persona, outcome
or data element is an error of the sources and not a review finding: it fails
`--strict`.

A report lists the first 1,023 findings of a target. The most severe
come first, whether they are issues of the sources or review findings, and by the
severity the project [declares](build-policy.md#declare-the-severity-of-an-issue-code)
for their code. Any further findings are counted, by severity and by kind, in one
`quality-issues-not-listed` finding as severe as the worst of them, so a strict
build still fails on an error it does not list. The summary names the most
frequent kinds first. The total that a command prints, and the number of each
kind, include the issues that are not listed: `3,412 quality issue(s), 1,023 of
them listed in the report`.

A link to a private Rust item is an `undocumented-item-reference` finding when a
source comment has the link. GraphArch does not publish the names of other
private items, so when only a Markdown page names one, as in `[Name]`, the name
stays ordinary text.

A `code-names-incomplete` warning says that a repository has more private names
than GraphArch keeps. A link to a name that is not known is then no error.

A competing-annotation finding lists at most 128 values with their sources, and
at most 255 KiB of text, and says so when there are more.
