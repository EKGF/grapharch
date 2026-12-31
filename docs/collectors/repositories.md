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

For a remote repository, clone it first:

```sh
git clone --branch develop https://github.com/example/my-ontologies.git
grapharch build my-ontologies
```

See the [family workflow](../usage/ontology-families.md).
Family discovery does not automatically import every Markdown, image, code file,
or HTML template: those require the appropriate workflow and specialised jobs.
Configured Git Markdown, code, image, and legal collectors read pinned blobs with
commit and blob provenance. See [Markdown](markdown-files.md) and
[images](images.md) and [code examples](code-examples.md) for those separate paths.

## The repositories of the same owner

For a repository on GitHub, a build with a `GITHUB_TOKEN` also lists the other
repositories of its owner. It reads `.grapharch/families.ttl` of the owner's
`.github` repository and `.grapharch/grapharch.ttl` of each repository, and
records the menu of [repository families](../usage/project-websites.md#repository-families).
When the repository names another root with `ga:familiesRepository`, the build
asks only for that root and the repositories that it lists, and with
`--families-checkout` for none.
It also takes the owner's name and website from its GitHub profile, for the
[row of the organization](../usage/project-websites.md#the-row-of-an-organization).
The project then has a `ga:familyMenu`. What a website may name follows the
visibility of its own repository.

## One identifier per file

The graph has one resource for each file, a `ga:SourceFile`. It is made of two
things: what tells the repository of the file from every other repository, and
the path of the file in that repository.

| The repository of the file | What stands for it |
| --- | --- |
| has a public Git remote `origin` | the address of the remote, whichever way it is written |
| has no public remote, and definitions declare the project | the IRI of the project |
| has no public remote and is inside the repository of such a project | the IRI of the project, and the place of the repository in it |
| has no public remote and is elsewhere, such as beside that repository | the IRI of the project, and the way from its repository, such as `../quay` |
| has no public remote, and no definitions declare the project | the name of its directory |

A checkout in another directory, and a pinned commit of the same public
repository, therefore give a file the same identifier. A file that is not
committed yet has the identifier that it keeps after the commit. The content
is not part of it, so a version of a file is another resource. A renamed file
is a new file.

- Every contribution of a collector that reads a file has a `ga:describesFile`
  link to it in the control graph. Two collectors that read one file link to
  the same resource, so their statements can be put together.
- A `ga:fileVersion` is the content that a file had when it was read, with its
  digest. The Rust collector states it for every Rust file.
- A file belongs to the innermost repository that holds it, so a file of a
  submodule belongs to the submodule.
- `ga:filePath` is the path from the root of the repository, as Git spells it:
  with the recorded case and Unicode form. `ga:sourcePath` is the path from the
  directory that you build, from which GraphArch makes the routes of a website.
- A file of the ontology that is part of the program belongs to the GraphArch
  repository.
- A symbolic link to a file is a file of its own, as it is in Git.
- The name of a directory is not unique. Two directories with the same name,
  without a public remote or a declared project, give files at the same path the
  same identifier. Two copies of one repository in directories with different
  names give the same file different identifiers. Add a remote or declare the
  project before you combine their graphs.
- The remote decides, also when the project states another `ga:repository`. A
  file in a fork and the same file in the original repository therefore have
  different identifiers, even when their content is the same.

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

A public registry link needs something that shows the package is there: the
root README links its registry page, or a workflow publishes it. A package name
in a manifest alone does not prove publication. A workflow publishes a package
when a step runs a publish command, uses a publishing action or receives an
upload token. So does a job that calls a reusable workflow, also one of another
repository, with an input such as `publish-crates: true` or with an upload token
among its secrets. GraphArch reads the calling workflow only: an input set by an
expression, or `secrets: inherit`, proves nothing.

**Repository → Packages & downloads** has one section for each package name.
Each registry the package goes to has a card there with the link to its registry
page, the command that installs it, its version, its manifest and its API
reference. A name that goes to several registries, such as a Rust crate with
Python bindings, is one section that names all of them. A package with no
registry page recorded shows its manifest without a link or a command. License coverage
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

The source collector parses the Python files of the documentation root,
subject to the usual discovery exclusions, whether or not the root contains
`pyproject.toml`. Without one, scripts and tests have no page. It records
source paths and the names and line numbers of top-level functions, classes
and class methods, also those that an `if` or `try` statement declares, with
their conditions. It also records the signatures of [overloads, registrations and
alternatives](../usage/code-reference.md#canonical-urls). GraphArch never executes
the Python it collects. The same Packages page renders the code components from the retained graph.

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
