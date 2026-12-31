---
title: Quality assessment
parent: Architecture
nav_order: 4
permalink: /other/architecture/quality-assessment/
grapharch:
  subject: urn:grapharch:docs:topic:other:architecture:quality-assessment
---

# Quality assessment of everything GraphArch finds and makes

**Status:** Proposal, 28 December 2026. Nothing here is implemented unless the
section "What exists today" says so.

GraphArch reads every kind of file in a repository and makes websites, PDFs and
datasets from them. On the way it learns what is wrong with them. This design
makes that a product of its own: one complete quality report for each build, and
a dashboard to explore it.

## Goals

1. **Everything is in one report.** Every warning and error of a build is in it,
   whatever the technology: RDF, OWL and SHACL, use cases and stories, Markdown,
   Python, TypeScript, Rust, Typst, diagrams, images, links, repository settings,
   and the generated website, PDFs and datasets.
2. **Nothing is cut off.** A report with 50,000 findings has 50,000 results.
   Summaries are for pages and terminals, never for the report.
3. **One format, from any tool.** GraphArch, inference-engine, triplify and tools
   of others all contribute in the same way.
4. **What was checked is as visible as what is wrong.** "No findings" and "not
   checked" never look the same.

Repairing sources, and running arbitrary programs found in a repository, are not
goals.

## What exists today

Each publication job writes a SHACL `sh:ValidationReport` in its own graph, with
kinds named after the EKGF Data Quality Ontology. See
[the build policy](../../usage/build-policy.md). A full
run of inference-engine over all RDF sources adds its findings, see
[Reasoning](../../usage/reasoning.md#the-full-run). That is the right base, with
these gaps:

| Gap | Where |
| --- | --- |
| A report lists at most 1,024 issues and counts the rest. Local builds of two repositories found 4,073 and 4,082 issues | `issue_budget.rs` |
| The issues are chosen while a target is planned, so what rendering finds later is not in the report | `grapharch-planner/src/plan/quality.rs` |
| One Typst warning fails the whole PDF, and its position and hints become one line of text | `compile_engine.rs` |
| Some warnings are only log lines, such as an image that is not embedded while rendering | about 20 `tracing::warn!` and `tracing::error!` calls, of which some repeat a recorded issue |
| Failed targets and unread revisions are only printed | `quick_build/published.rs` |
| One issue can be stored several times: 51 issues of one kind were 153 results | per-target contributions |
| The report is in `documentation.nq`, outside the published site, in a file that was 459 MB for one repository | output layout |
| Nothing records which checks ran | — |

## Two passes

```mermaid
flowchart TB
    subgraph P1[Pass 1: build and assess]
        C[Collect] --> D[Reason and document] --> R[Render websites, PDFs, datasets]
        K[Checks]
    end
    C & D & R & K --> Q[(Quality report, RDF)]
    X[Reports of other tools] --> Q
    subgraph P2[Pass 2: report]
        L[Load the report into the knowledge graph] --> B[Render the dashboard]
    end
    Q --> L
```

**Pass 1** makes every output and writes the report while it works. Collectors,
documentors, renderers and checks send findings to one recorder. The recorder
streams them to the report, so their number is not limited by memory.

**Pass 2** loads the finished report like any other RDF source and renders the
dashboard from it. The dashboard knows only the report's vocabulary, never which
tool found something.

Rules:

- **It ends.** Pass 2 never starts another pass. A problem in the dashboard goes
  to the terminal and the exit status.
- **Pages of pass 1 do not change.** They link to the dashboard at a fixed
  address, and do not show counts.
- **The verdict comes last.** `--strict` judges the whole report, after pass 2.
  `--fail-fast` still stops at the first problem.
- **A failed output does not lose the report.** When a PDF fails, its finding is
  in the report and the dashboard is still made.

## The format

| Question | Vocabulary |
| --- | --- |
| Which check ran, on what, by which tool, how did it end? | [EARL](https://www.w3.org/TR/EARL10-Schema/) |
| What is wrong, where, and how serious is it? | SHACL validation results |
| What kind of problem is it? | EKGF Data Quality Ontology, and kinds that tools define themselves |
| Which data does the report belong to? | DQV, `dqv:hasQualityMetadata` |
| Which run made it, from which revision? | PROV |

SHACL's result vocabulary is used for all technologies, not only for RDF. A
result needs a focus node, a severity, a message and a kind. A Python file or a
PDF page has an IRI in the knowledge graph, so it can be a focus node.

**Checks.** Each check of each subject is one `earl:Assertion`. A subject is a
file, an ontology, a dataset, a use case tree or a generated output, not each
single item in it.

| Outcome | Example |
| --- | --- |
| `earl:passed` | An ontology without contradictions |
| `earl:failed` | A Typst document with an error |
| `earl:cantTell` | A check that stopped at a limit |
| `earl:inapplicable` | An ontology check in a repository without ontologies |
| `earl:untested` | A check that is switched off, or whose tool is missing |

EARL has no severity, so a check fails when it has a result of severity
`sh:Violation`. With only warnings it passes, and the dashboard shows both.

**New shared terms.** These go into the Data Quality Ontology, so that every tool
can use them. The first three replace GraphArch's own terms.

- the source file, relative to the repository
- the line and column, start and end
- the suggested fix
- the link from an EARL result to its SHACL results
- the code that a tool itself uses, such as Ruff's `F401`

EARL 1.0 is a W3C Working Group Note of 2017, not a Recommendation. This design
uses only its small core.

**Identity.** The IRI of a finding is made from its kind, what it is about, the
property or rule, and the file. The line is not part of it, because lines move
when a file is edited. Equal findings of one file get a sequence number. So a
finding is stored once, however many outputs show it, and two builds can be
compared.

## Where findings come from

**GraphArch itself.** Every warning and error goes through the recorder. A log
line may repeat a finding, but never replaces it. A repository lint refuses new
`tracing::warn!` and `tracing::error!` calls outside the recorder, with a short
list of exceptions for messages about the running program, such as a browser that
does not open.

**Use cases.** All kinds that exist today are in the report completely: stories
without an outcome, queries that no story uses, colliding slugs, unknown
stereotypes, missing descriptions. They get their own section in the dashboard,
by use case.

**RDF, OWL and SHACL.** `inference-engine` runs as a library in every build, with
the repository's own shapes. A trial on 98 files of one repository took about one
second and gave 383 findings that GraphArch does not report today.

**Typst.** Each diagnostic becomes a finding with its file, position and hints. A
warning no longer fails the PDF. The position is traced from the generated Typst
to the source fragment it came from, where that is known.

**Generated output.** Links, images and headings of the website, PDF limits and
fonts, and the syntax of datasets. The focus node is the output, with a link to
its source.

**Code.** GraphArch already parses some languages, and reports what it cannot
read. Deeper checks belong to the tools of each language. GraphArch reads their
reports instead of repeating their work:

| Input | Tools |
| --- | --- |
| SARIF 2.1.0 | Many linters and security scanners |
| Cargo's JSON messages | rustc, Clippy |
| SHACL reports and EARL in RDF | inference-engine, triplify, pySHACL, test suites |

One SARIF collector covers most languages. A native format is added only where a
common tool cannot write SARIF.

**Running tools.** GraphArch does not start linters by itself, because their
configuration can run code from the repository. A CI job runs them first and
leaves their reports in a directory that GraphArch reads. When it finds Python
files and no report about them, the check is `earl:untested`.

## The report as an output

- `quality-report.nq` is published with the website, compressed when it is large.
  It has all assertions and results, and nothing else.
- Its size grows with the number of findings. Writing, loading and rendering use
  streams and the store, never a list of all findings in memory.
- The terminal prints a summary, as it does now.
- The manifest has the counts and the address of the report, not the issues.

A report can name files and quote content. It is as confidential as the
repository, and is published only where the website is.

## The dashboard

1. **Overview:** findings by severity and by area (data, use cases, documents,
   code, outputs), and the outcome of every check with its tool and version.
2. **By subject:** one page for each file, ontology, dataset, use case tree or
   output that has findings, with links to the item and its line in the source.
3. **By kind:** what the kind means, why it matters, how to fix it, and where it
   occurs.
4. **Own and vendored content apart.** Vendored content is complete in the report
   and is not counted in the headline numbers.

Thousands of findings are split over static pages, grouped by subject and kind. A
page states the full count and links to the rest. The site search covers kinds
and subjects.

Later: changes since the previous build, and one dashboard over all repositories
of a family.

## Order of work

Each step is useful on its own and keeps existing sites correct.

1. **Shared terms** in the Data Quality Ontology.
2. **The recorder:** the complete report as a file of its own, without the limit
   of 1,024, and each finding stored once.
3. **All of GraphArch's own findings**, including rendering, Typst and failed
   outputs, and the lint that keeps it so.
4. **Checks as EARL assertions.**
5. **Pass 2** and the dashboard, which replaces the current pages.
6. **`inference-engine check`** in every build.
7. **Reports of other tools:** SARIF, Cargo, SHACL and EARL.

## Acceptance

- A test repository with one known problem for each area gives exactly those
  findings, each with its file and line where the format has one.
- A build with 100,000 findings has all of them in the report, within a fixed
  memory limit.
- A Typst warning gives a PDF and a finding. A Typst error gives a finding and a
  complete website.
- Every check has an outcome, also when its tool is missing.
- A second build of the same revision gives the same report, byte for byte.
- The number of findings in the terminal, the manifest, the dashboard and the
  report is the same.

## Decisions to make

1. **Vendored content:** out of the headline numbers, as proposed, or counted?
2. **Missing descriptions:** thousands of them hide the rest. Proposed: complete
   in the report, one line per ontology or taxonomy in the dashboard.
3. **`--strict`:** proposed is that it counts findings of other tools too, with
   the severity that the tool gave.
4. **Running linters:** proposed is only reading reports. The alternative is that
   a project can allow named tools.
