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
and inherited type membership (`rdfs9`), using the published native
`inference-engine`. It does not implement full RDFS entailment, OWL reasoning,
datatype reasoning, or automatic import fetching. The engine also supplies
broader APIs; GraphArch currently exposes only this tested profile.

A build reasons over each original logical graph that holds subclass
assertions, separately, before documentation reads it. Each graph has finite
budgets: 64 rounds, 250,000 inferred tuples, 25,000,000 examined rows and
512 MiB of scratch. A graph whose budget runs out or whose reasoning fails is
published without its inference, and the build reports a
`reasoning-budget-exhausted` or `reasoning-failed` error-level quality issue;
`--strict` and `--fail-fast` then fail the build.

To reason explicitly after collecting into a persistent store, select one
original logical graph; the budgets default to the build's and can be
overridden:

```sh
grapharch publication reason --store output/kg --project urn:project \
  --default-graph --rounds 20 --inferred 100000 --matches 1000000 \
  --scratch-bytes 67108864
```

Use `--graph https://example.org/ontology` instead of `--default-graph` for a
named graph. Selection never means an implicit union. Physical contribution,
control, generated documentation and previous inferred graphs are excluded from
reasoning input. Collectors' retained skolem IRIs remain distinct RDF terms.

The command prints completed work counters as JSON. An exhausted budget,
read/write error, cancellation, superseded attempt or changed collected input
fails the command. Private scratch is cleaned before promotion. Contribution cleanup
and head changes share one transaction. A failed run cannot replace the previous
successful contribution; existing pinned revisions remain readable.

Current documentor inputs can include the completed inference contribution,
while the reasoner always recomputes from collected assertions. Collection edits
or deletion invalidate dependent reasoning. Recompute before assembling a new
revision; an outdated inference contribution is rejected rather than reused.
Builds recompute it automatically.

Each completed contribution retains its input snapshot, exact profile revision,
engine and catalogue versions, selected rules, logical graph and resource limits.
Statement records retain their RDF subject, predicate and object, asserted or
inferred origin, rule and premise links. These records survive dataset export
and import. Retained class diagrams show inferred generalizations with a dashed
shaft, a triangle and an `inferred` label in both the picture and accessible
description. An asserted duplicate remains one solid relationship. HTML and PDF
consume the same retained diagram projection without rerunning inference.
