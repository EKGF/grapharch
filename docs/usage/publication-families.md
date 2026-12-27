---
title: Specification, companion site, and PDF
parent: Usage
nav_order: 6
permalink: /usage/publication-families/
grapharch:
  subject: urn:grapharch:docs:topic:publication-families
---

# One knowledge graph, distinct publications

An ontology project can publish a specification, a companion website, and a PDF.
They are separate publications with separate target identities. They share
identified resources and selected fragments, rather than being three skins over
an identical document.

| Publication | Reader purpose | Typical content | Renderer |
| --- | --- | --- | --- |
| Specification | Find the authoritative definition | Terms, constraints, conformance, references, publication status | `specification` |
| Companion website | Understand the ideas and learn to use them | Overview, stories, guides, tutorials, showcases | `website` |
| PDF edition | Review or approve a document | Explicit document order, contents, references, glossary, appendices | `typst` |

Authority comes from the identified publisher and publication process. A
standards-style layout alone does not confer approval. Draft and final editions
must declare their actual status.

## Model each publication explicitly

A `ga:Project` can have several `ga:Target` resources. Each target binds a scope,
profile, renderer, and destination. A scope chooses which documented subjects
belong in that publication. A profile arranges their components using placements.

A specification and PDF may share a scope while using independent profiles. A
companion site usually has a different scope and profile: its guides should not
silently become normative specification sections. A shared explanation can be
reused deliberately in more than one profile.

For example, these are distinct target definitions, not renderer-wide global
settings:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix ex: <urn:example:> .

ex:project a ga:Project ; ga:target ex:spec, ex:site, ex:pdf .
ex:spec a ga:Target ;
    ga:scope ex:reference-content ; ga:profile ex:spec-order ;
    ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer> ; ga:destination "spec/develop" .
ex:site a ga:Target ;
    ga:scope ex:guides-and-stories ; ga:profile ex:site-navigation ;
    ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; ga:destination "companion" .
ex:pdf a ga:Target ;
    ga:scope ex:reference-content ; ga:profile ex:approval-document ;
    ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; ga:destination "pdf" .
```

This snippet shows the target relationships; a complete project also declares
scope members, profiles, placements, fragments, and specification metadata.
Output directories must be separate and non-overlapping unless one target
declares that it contains another. Deployment can mount the companion output at
`/dprod/`, the specification at `/dprod/spec/develop/`, and the document at an
appropriate download URL. Those public URLs and the local artifact directories
are different concerns.

## Compose targets and link between them

A target can contain other targets of the same project. Their destinations nest
beneath its own, so one output tree has the deployed layout:

```turtle
ex:site ga:destination "site" ; ga:containsTarget ex:spec, ex:pdf .
ex:spec ga:destination "site/spec/develop" .
ex:pdf ga:destination "site/pdf" .
```

Nesting without the declaration, or a contained target at the container's own
destination, fails planning. Republishing the container keeps the contained
outputs; a container file at a contained destination is a collision.

A link whose destination is a bare target IRI, in Markdown or in authored HTML
such as a custom metadata row, resolves to the relative path from the page to
that target's entry file: `index.html` for an HTML target, the PDF for a Typst
target. An IRI declared as a target but not registered by the project fails.

```markdown
Read the [specification](urn:example:spec) or download the [PDF](urn:example:pdf).
```

## Build every target

`grapharch build` publishes every target that the configuration of the source
directory, such as `.grapharch/grapharch.ttl`, declares, and `grapharch serve`
[previews](local-preview.md) the same output. Each target has one predictable
place beneath the output directory:

| Target | Place |
| --- | --- |
| Any target | Its `ga:destination` |
| A specification with an `ga:ontologySource`, in a project with a website | Its `ga:destination` beneath the website's |

These are the places the `publication` commands use, so a deployment finds the
same files. GraphArch's own documentation declares a website at `site` and an
ontology specification at `spec/develop`, and gets `site/index.html` and
`site/spec/develop/index.html`.

The command prints the page to open. That is the website when it contains every
other target, as above or with `ga:containsTarget`. Otherwise GraphArch writes an
`index.html` in the output directory that lists the targets.

Select one target by its IRI:

```sh
grapharch build --target urn:example:spec
```

A specification that a website publishes beneath itself is built with that
website.

Each target is collected on its own. A build of several collections writes the
documentation graph of each to its own file, such as
`documentation.site.nq`; with one there is one `documentation.nq`.

Two targets with the same place, or one inside another that does not declare it,
stop the build before anything is written. PDF and RDF targets own only their
files, so they may share a directory. A target that cannot be built is reported,
the others are published, and the exit status is nonzero; with `--strict` or
`--fail-fast` the build stops there. A specification, specification-pages,
bookshelf or Typst target must publish an
[ontology family](ontology-families.md).

## Pin the family to one revision

Collect and document the sources, assemble one accepted revision, then resolve
each target against that revision. Each target gets its own pinned plan and
publication-job record. Readers can identify exactly which source revision each
publication represents, even when its selection and arrangement differ.

The [DPROD showcase](examples.md) exercises this flow. It publishes:

- A specification containing generated ontology and SHACL reference fragments.
- A multipage companion website containing an introduction, a story, and a guide.
- An independently planned review PDF, with the worked example arranged as an appendix.

The companion prose is excluded from the specification and document profiles.
The test removes the input files, restores the exported KG, and renders all three
targets. It checks shared revision provenance and separate profiles.

The specification renderer also emits a paired PDF for its own download button.
That is a rendition of the specification target; it is distinct from the
independently planned review document. When the family's Typst targets already
publish the PDF editions, set `ga:pairedPdf false` on the specification target
and link the editions by target IRI, for example in a custom metadata row, so
the same document is not published twice.

A website target likewise publishes a companion PDF of its pages, linked from
its header. Set `ga:pairedPdf false` on the website target to publish no
companion PDF and no download link.

```turtle
<urn:example:spec> ga:pairedPdf false ; ga:metadataRow <urn:example:pdfs> .
<urn:example:pdfs> a ga:MetadataRow ; ga:order 1 ; ga:field "custom" ;
    dct:title "PDF editions:" ;
    ga:body """<a href="urn:example:pdf">Community draft</a>""" .
```

## CLI and implementation boundaries

All these renderers are part of the same Rust library and CLI. The persistent
`publication assemble`, `publication plan`, and `publication render` operations
can work with explicit targets. `publication build-revision` collects and
documents one exact content commit with definitions from an exact controlling
commit, then resolves and renders the selected targets from a restored KG; see
[exact-revision builds](publication-pipeline.md#exact-revision-builds). The
DPROD showcase builds this way, with `specification/`, `website/`, and `pdf/`
output directories. `grapharch build` builds [every
target](#build-every-target).

## PDF edition names

Every PDF edition is named from definitions, so its URL tells readers what they
download: `<authority>-<document-type>-<document-name>[-<edition>].pdf`, such as
`ekgf-spec-use-case-ontology-pr-23.pdf`.

| Segment | Declared by |
| --- | --- |
| authority | `ga:slug` of the target's `ga:publisher` |
| document type | `ga:slug` of the target's `ga:documentType`: `ga:SpecificationDocument` (`spec`), `ga:OverviewDocument` (`overview`), `ga:SubmissionDocument` (`submission`) or `ga:ReviewDocument` (`review`) |
| document name | the target's `ga:slug`, else the `ga:slug` of the family its profile publishes |
| edition | [the build](#how-a-build-finds-its-edition), or the input `--edition` of the `publication` commands |

Slugs are lowercase ASCII letters and digits in hyphen-separated words. A missing
declaration is an error; nothing is derived from titles.

### How a build finds its edition

`grapharch build` and `grapharch serve` find the edition themselves:

| What is built | Edition | Example |
| --- | --- | --- |
| the default branch of the repository | none | `ekgf-spec-core.pdf` |
| another branch | the slug of its name | `feature/new-terms` gives `ekgf-spec-core-feature-new-terms.pdf` |
| a pull request, or a merge request on GitLab, in CI | `pr-<number>` | `ekgf-spec-core-pr-23.pdf` |
| a tag | its name as a slug, without the `v` of a version | `v1.2.0` gives `ekgf-spec-core-1-2-0.pdf` |
| no Git repository, or a case that is not certain | none | `ekgf-spec-core.pdf` |

On GitHub Actions and GitLab CI/CD, the build first uses what the CI run says
about its own repository. Elsewhere, and for another repository that a run
clones, it uses Git only. It makes no network request for this.

- Git knows the default branch from `origin/HEAD`, which `git clone` records.
  Without it, a build outside those CI systems has no edition. The command
  `git remote set-head origin --auto` adds it.
- A commit of the default branch can also have a tag. It gets the edition of
  the tag only when the CI run is for the tag, or when you check out the tag and
  the default branch has newer commits. If the commit has several tags, the
  checkout does not say which one you mean, and there is no edition.
- Two names can give the same slug: `feature/quay` and `feature-quay` do, and
  so does every pair of names that only differ after 64 characters. A branch
  called `pr-23` has the edition of pull request 23. If you publish such builds
  in one place, the last one replaces the others. Give the branches other
  names, or state the edition.

A website with [versions](chapters.md#versions) gives each version the edition
of its own branch or tag, whichever branch the build is for.

The project can state the edition itself with `ga:edition "draft"` on the
`ga:Project` or [site overlay](site-overlays.md) of its own definitions. The
value `default` asks for the names without an edition.

The edition changes the names of the PDFs of PDF targets and specification
targets, and the links to them. It does not change the addresses of pages, or of
the PDFs that GraphArch makes for a website. A build in a directory with an
earlier edition replaces it: the PDFs of the earlier edition are removed, and
other files that GraphArch did not write stay. The build plan in
`documentation.nq` gives the edition of each output with `ga:edition`.

### The `publication` commands

`--edition` is required for every PDF that a `publication` command renders. Pass
`default` only for the build of the declared default branch, which publishes the
unsuffixed name. Every other build passes its branch slug, `pr-<number>` for a
pull-request preview, or the release version, so builds of different branches
never overwrite each other's PDFs. A PDF build without `--edition` fails.

A `ga:TypstRenderer` target owns exactly its one PDF file, not its destination
directory, so several PDF targets can share one directory such as `pdf/`. A
second target resolving to the same file name fails with a collision. The
target's manifest, Typst source and compiler inputs are retained beside the
output root in `.grapharch/files/`, outside the published tree. A
`ga:SpecificationRenderer` target names its paired PDF the same way inside its
own directory. Under a composing website, a PDF target's destination resolves
beneath the website's output like any other target.
