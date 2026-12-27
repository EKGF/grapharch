---
title: Repository Scanners
parent: Usage
nav_order: 15
permalink: /collectors/repositories/
grapharch:
  subject: urn:grapharch:docs:collectors:repositories
---

# Repository Scanners

Repository discovery locates supported files and dispatches specialised
collectors. It is transport and provenance, not a single collector that
understands every file or every RDF resource kind.

## What it documents

Family builds discover RDF files supporting [ontologies, families and modules](../documentable-things/ontology-families.md),
[SHACL](../documentable-things/shacl-shapes.md),
[SKOS](../usage/skos-taxonomies.md), and [EKGF use cases](../usage/use-case-trees.md).
RDF types and explicit membership determine recognition. A folder named
`taxonomies` or `modules` does not establish semantic membership.

## Choose local edits or a remote revision

For an existing local checkout with its configuration in
`.grapharch/grapharch.ttl`:

```sh
grapharch build ../my-ontologies
```

This reads the working tree, including uncommitted edits. The documentation KG
records that state; it does not claim those edits equal a committed revision.

For a remote GitHub repository:

```sh
grapharch publication build-family --github example/my-ontologies \
  --git-ref develop --output-root output/remote-family
```

Replace the repository with your own. A branch tracks its latest fetched commit
on each build; a full commit ID pins an immutable input. `--git-repository URL`
also accepts other Git hosts. Without `--git-ref`, the remote default branch is
used. A cached bare repository avoids repeated full clones; jobs read the one
resolved commit, not a changing checkout.

The source must supply unambiguous project/target hints, or the command needs
explicit definitions, project, and target overrides. See the [family workflow](../usage/ontology-families.md).
Family discovery does not automatically import every Markdown, image, code file,
or HTML template: those require the appropriate workflow and specialised jobs.
Configured Git Markdown, code, image, and legal collectors read pinned blobs with
commit and blob provenance. See [Markdown](markdown-files.md) and
[images](images.md) and [code examples](code-examples.md) for those separate paths.

## Collect one RDF file from Git

A website project can explicitly collect one RDF file from a remote repository
without discovering and documenting every vocabulary in that repository:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:example:docs> ga:collector <urn:example:governance-source> .

<urn:example:governance-source> a ga:CollectorUse ;
    ga:collectorType ga:GitRdfFileCollector ;
    ga:source "https://github.com/EKGF/ekg-ontologies.git" ;
    ga:sourcePath "ekgf-artifact-governance.ttl" ;
    ga:gitRef "HEAD" .
```

This configuration fragment belongs in the surrounding project's publication
definitions. It uses the configured-source path of the
[website build](../usage/self-hosting.md), not a separate new CLI collection kind.

`ga:source` names the repository. `ga:sourcePath` selects one regular RDF blob
using a relative path without traversal. `ga:gitRef` is required: use `HEAD`
for the latest fetched default-branch commit, a branch or tag name, or a full
commit ID for an immutable selection. The collected graph retains the concrete
observed commit and blob provenance even when the requested reference can move.
Cached Git data avoids cloning the whole repository again on each run.

When the repository, the reference or the file cannot be read, `grapharch build`
ends with an error that names the source, the file that names it and the cause.
Otherwise a short outage of the host would remove pages from a live website.
`grapharch serve` reports it as a warning, shows the rest and tries again at the
next change. A mistake inside the file, such as invalid syntax, is a quality
issue in both.

The collector retains RDF assertions; it does not rewrite imported terms into
GraphArch's namespace. Documentation scope and profiles select the terms and
arrange their reference entries. To read a publisher's RDF download instead, use
the [RDF URL Collector](rdf-urls.md).

## Repository documents and package listings

A zero-configuration build recognizes root `CONTRIBUTING.md` and
conventional root license files such as `LICENSE`, `LICENSE-MIT`,
`LICENSE-APACHE` and `COPYING`. It retains them as typed pages and
places their content in canonical repository information pages. Plain-text licenses
keep their formatting. License documents and a manifest's SPDX
expression can both appear, including for projects with dual licenses.

A website with a `ga:Project` does the same for a license file without an
extension at the root of its content. A `LICENSE.md` there is an ordinary page,
and a `LICENSE.txt` is a text file at its own address.

The build also retains candidate registry listings from manifests and
from the destinations of linked badges in the root README. Ordinary
links to dependencies remain references. README recognition covers package URLs on crates.io, npmjs.com
and pypi.org. The canonical listing URL identifies the same graph
resource across repeated links and manifest observations. GraphArch
does not contact those registries to infer publication status.

Repository websites separate Documentation from Repository. The latter contains
four pages: Releases, Packages & downloads, Licensing & copyright, and
Contributing. Conventional README sections are retained in RDF with explicit
topic roles and moved to their canonical page. Recognized badge Markdown is
retained as source evidence rather than repeated in the overview. Ordinary
images, code examples, and unrecognized headings stay in the documentation.

Public registry links require an explicit collected README listing reference;
a package name in a manifest alone does not prove publication. License coverage
is explicitly limited to collected license documents and README declarations;
GraphArch does not claim that dependencies or all third-party materials have
been audited.

The header and footer share the article/sidebar column grid. Drag the divider
or use its arrow keys to resize the sidebar; Enter resets its width. The width
is stored per documentation-project IRI in browser local storage. Mobile screens
use compact navigation; wider screens expand the frame to 2,160 pixels. The
footer records the generator version and links to the repository host and
recorded package listings.

## Python package metadata and source declarations

For a zero-configuration build, GraphArch reads PEP 621 project metadata
from `pyproject.toml`. **Repository → Packages & downloads** shows the
package description, supported Python versions, runtime requirements and
console commands with their declared entry points. These details can
be shown for a package that has no observed registry listing.

When the documentation root contains `pyproject.toml`, the source
collector parses Python files at the root and beneath `src/`, subject
to the usual discovery exclusions. It records source paths and the
names and line numbers of top-level functions, classes and class
methods. GraphArch never executes the Python it collects. The same
Packages page renders the code components from the retained graph.

## GitHub repository profiles

To audit repository features and pull-request settings, add
`.github/repository-profile.toml` at the repository root.

```toml
profile = "example/public-rust"
```

Set `GRAPHARCH_REPOSITORY_PROFILES` to the path of a trusted TOML policy file
provided by the build environment. The repository declaration selects a
profile and the policy file supplies its expected values.

```toml
[profiles."example/public-rust"]
owner = "example"
fork = false

[profiles."example/public-rust".settings]
has_issues = true
allow_squash_merge = true
allow_merge_commit = false
delete_branch_on_merge = true
```

The boolean settings are `has_issues`, `has_projects`, `has_wiki`,
`has_discussions`, `allow_squash_merge`, `allow_merge_commit`,
`allow_rebase_merge`, `allow_auto_merge`, `delete_branch_on_merge`,
and `allow_update_branch`. Omitted settings are outside the profile.

An online audit reads current settings for the public, non-archived GitHub
repository at the checkout's origin. It checks the repository owner and fork
status against the selected profile. GraphArch records the policy digest and
the expected and observed values in the knowledge graph.
The Repository chapter's quality report lists mismatches and unavailable
evidence. Offline builds with a declaration report that the profile could
not be verified, and so does a build that GitHub refuses because its rate limit
is used up.
