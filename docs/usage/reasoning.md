---
title: RDFS reasoning
parent: Usage
grapharch:
  subject: urn:grapharch:docs:topic:usage:reasoning
---

# RDFS reasoning

The Reason stage derives facts between collection and documentation. Every
build runs it.
Its `rdfs-subclass` profile executes exactly subclass transitivity (`rdfs11`)
and inherited type membership (`rdfs9`), with
[`inference-engine`](https://github.com/legra-ai/inference-engine). It does not
implement full RDFS entailment, OWL reasoning, datatype reasoning, or automatic
import fetching.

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
