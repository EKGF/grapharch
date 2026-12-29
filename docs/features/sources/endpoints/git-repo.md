---
title: Git repositories
parent: Collect existing sources
nav_order: 3
permalink: /features/sources/endpoints/git-repo/
grapharch:
  subject: urn:grapharch:docs:topic:features:sources:endpoints:git-repo
---

# Read a repository without copying it into your documentation project

GraphArch reads a local checkout of a Git repository. Source content remains in
its owning repository; generated publications go into the chosen output directory.

## The working tree and exact revisions

- **Working tree:** `grapharch build` reads the files as they are, including
  uncommitted changes, without changing them. For a remote repository, clone it
  first and check out the branch, tag or commit you want.
- **Exact revisions:** a website can also publish
  [versions](../../../usage/chapters.md#versions) of a specification from branches,
  tags, commits and pull requests. GraphArch resolves each of them once and reads
  its files from that exact commit.

Independent RDF files are collected separately. Repository-owned publication
hints can identify the family, its publisher, and the requested output, avoiding
a second copy of that configuration in the tool's repository. Configure
submodules as separate sources.

## Keep the source revision visible

The KG retains commit identity, author and committer attribution, timestamps,
and immutable source-file locations. A remote build records the selected
commit. Local working-tree provenance identifies HEAD as its basis while content
hashes identify the files actually read; uncommitted content is not described as
identical to HEAD.

See the [ontology-family source commands](../../../usage/ontology-families.md)
for local and remote configuration and the
[publication workflow](../../workflow.md) for CI use.
