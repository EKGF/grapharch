---
title: Reasoning
parent: Usage
grapharch:
  subject: urn:grapharch:docs:topic:usage:reasoning
---

# Reasoning

Every build reasons twice with
[`inference-engine`](https://github.com/legra-ai/inference-engine). A small run
before documentation gives the pages their inherited classes. A
[full run](#the-full-run) over all RDF sources together derives everything that
follows from them and finds what is wrong with them.

## The run for the pages

The Reason stage derives facts between collection and documentation.
Its `rdfs-subclass` profile executes exactly subclass transitivity (`rdfs11`)
and inherited type membership (`rdfs9`). A page shows these facts beside what the
sources state, so there are no others here.

A build reasons over each original logical graph that holds subclass
assertions, separately, before documentation reads it. There is no implicit
union of graphs. Previously inferred facts and generated documentation are never
input. A fact that a source states is not inferred again.

## Memory and disk space

There is no fixed limit to the size of a graph or to the number of facts. The
stage uses what the machine, or its container, has free when it starts:

- The engine gets half of the free memory. What has no room there goes to
  temporary files, in the temporary folder of the system (`TMPDIR`).
- The facts it finds are stored in the memory of the build. The stage stops
  before the machine runs out: 5% of the memory stays free, or 1 GiB on a
  machine with more than 20 GiB.

A graph for which the machine has enough gets the same facts on every machine,
and `documentation.nq` is the same.

If the machine has too little for a graph, that graph is published without any
inferred facts, never with a part of them. The build reports a
`reasoning-out-of-resources` quality issue of level error. It says what ran out,
how much was free, and how many facts were found by then. Any other failure is
reported as `reasoning-failed`. `--strict` and `--fail-fast` then fail the build.

## What is kept

The inferred facts are a contribution of their own in the knowledge graph, so
they can be told apart from what the sources state. Each reasoned graph also has
a record with its input snapshot, the profile and its revision, the versions of
the engine and of the rule catalogue, and the rules. These records survive export
and import.

A changed or deleted source invalidates the inference that depends on it, and
the next build computes it again. A failed run never replaces an earlier
successful one.

Class diagrams show inferred generalizations with a dashed shaft, a triangle and
an `inferred` label, in both the picture and the accessible description. If a
source states the same relationship, the diagram has only one solid line. HTML
and PDF use the same diagrams.

## The full run

The full run takes the statements of every RDF and OWL source of the project,
whether it is a file, a web address, a file in a Git repository or a SPARQL
endpoint. They are one graph here, because an ontology in one file and the data
in another belong together. What GraphArch states about Markdown, code and other
files is not part of it. Nothing is fetched for `owl:imports`: collect an imported
ontology to have it used. An import that is not collected, or a term of OWL
that OWL 2 RL has no rule for, is no quality issue; the validation report in the
graph has a note about it.

The run applies all rules of OWL 2 RL and checks the data against the SHACL
shapes among the sources. It has three results:

- **Derived facts**, such as the class of a resource that follows from the domain
  of a property. They are in `documentation.nq` as contributions with the
  `ga:stage` `"infer"`. No page shows them, because a page would present them as
  something that a source states.
- **A SHACL validation report** with every finding, in a named graph of the same
  contribution.
- **Quality issues**, one for each finding, with the file and line where that is
  known. They are in the [Quality chapter](chapters.md#quality) of the website, the
  PDF and the manifest, like all other issues.

A project whose RDF sources did not change is not reasoned over again.

If the machine has too little memory and disk space for the run, or it fails, the
website is complete but the sources are not checked. The build says so with an
`inference-out-of-resources` or `inference-failed` warning.

### What it finds

| Code | Level | Example |
| --- | --- | --- |
| `data-quality:` and a name, such as `data-quality:MemberOfDisjointClasses` | `error` when the data contradicts itself, `warning` when something could not be checked | A resource in two classes that exclude each other |
| `shacl:` and a name, such as `shacl:MinCountConstraintComponent` | The severity of the shape | A resource without a value that a shape requires. `shacl:DatatypeConstraintComponent` is also the code of an invalid literal, such as `"long"^^xsd:integer`, which is an `error` without any shape |
| `data-quality:StatementWithoutEffect` | `warning` when a shape was not used, otherwise `info` | A shape that names a severity that does not exist |

The names are those of the EKGF Data Quality Ontology and of SHACL. A constraint
component that your own shapes declare has its IRI as its code.

An `error` never stops a normal build. It does fail `--strict`.

### Turn it off

[Declare another severity](build-policy.md#declare-the-severity-of-an-issue-code)
for one kind of finding, or turn the whole run off for a project or its site
overlay:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:example:overlay> a ga:SiteOverlay ;
    ga:inference false .
```
