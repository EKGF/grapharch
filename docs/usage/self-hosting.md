---
title: Self-hosted documentation
parent: Usage
nav_order: 4
grapharch:
  subject: urn:grapharch:docs:topic:self-hosting
permalink: /usage/self-hosting/
---

# Grapharch documents itself

This site is a publication of Grapharch's own documentation knowledge graph.
It exercises the production collectors, graph writer, assembler, planner, and
website renderer. There is no separate documentation-site generator.

## Build the site

From the repository root:

```sh
cargo run -- build docs
```

The build creates a static site in `docs/.grapharch/output/site` and exports its
complete KG to `docs/.grapharch/output/documentation.nq`. To preview the site while
you write, serve it:

```sh
cargo run -- serve docs
```

All local links and heading references must resolve. Invalid navigation,
colliding routes, and unsupported constructs are hard errors. The previous
complete site remains available if a later generation fails.

## Choose a named website theme

Repository metadata supplies content, not a theme.

A profile needs only the theme IRI to choose a bundled design:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:my:profile> ga:theme ga:RepositoryTheme .
```

| Theme | Design |
| --- | --- |
| `ga:RepositoryTheme` — Repository | The dotenvage design: aligned header, resizable sidebar, wide responsive frame and shared footer. Works with or without software-project facts. |
| `ga:EkgfDocumentationTheme` — EKGF documentation | EKGF and OMG identity, documentation tabs and the EKGF footer. |
| `ga:EkgfSiteTheme` — EKGF site | The ekgf.org website: EKGF logo, sections and OMG mark in one header row, a gradient landing hero, Roboto and the EKGF footer. |
| `ga:EkgfProjectTheme` — EKGF project | EKGF project and landing-page presentation. |
| `ga:EkgfTheme` — EKGF | EKGF community presentation. |

An explicit theme always wins. Without one, the retained `ga:repository` URL
identifies the GitHub owner. The theme catalogue maps `ekgf` to EKGF documentation
and `legra-ai` to Repository. Other owners, repositories without a recognized
owner mapping, and publications without a repository use Repository.

Owner defaults are RDF: a canonical, lowercase GitHub owner IRI can declare
`ga:defaultWebsiteTheme` in the retained publication definitions. Custom themes
can inherit a named design with `ga:baseTheme`. Unknown themes and ambiguous
owner defaults are errors. No GitHub API request is needed to select a theme.
The selected IRI is visible in the generated `grapharch-theme` meta tag. The
Reader, Specification and Overview themes use the Repository layout on websites
and retain their document styling for PDF and single-document HTML.

## Model topics, not filenames

Markdown frontmatter supplies a stable logical identity and publication hints:

```yaml
---
title: Self-hosted documentation
parent: Usage
nav_order: 4
permalink: /usage/self-hosting/
grapharch:
  subject: urn:grapharch:docs:topic:self-hosting
---
```

`grapharch.subject` identifies the document in the KG. Keep it unchanged when
renaming or moving the file. `permalink` can preserve the website route across a
move. Titles and parent relationships describe navigation; source paths record
where the content came from.

Within a document, headings identify `ga:Topic` resources. Each topic links to
ordered Markdown fragments; fenced code blocks become queryable `ga:Example`
resources with a language and source provenance. The collector retains the
original document as well as these logical constructs.

Website assembly binds selected topic fragments into publication components.
The renderer reassembles the plan's fragments into pages, resolves links against
the selected graph resources, and builds navigation and page contents from KG
metadata. It never opens a Markdown source file.

## Ontology specification

The project also declares a specification target with
`ga:ontologySource "https://ekgf.org/ontology/grapharch"^^xsd:anyURI`: the
ontology that is part of the program itself, not a file beside the pages. During
collection, the build reads it as RDF, generates reference fragments for its named OWL
classes and properties, and publishes the standards-style reference at
[spec/develop/](../spec/develop/index.html). The target metadata declares its
publisher, draft status, version links, and publication date.

The generated reference retains definitions, scope notes, RDF examples, domains,
ranges, and supported OWL union expressions. Required annotations and unsupported
anonymous expressions are hard errors. The current reference documentor supports
named union members, not arbitrary nested OWL expressions.

Specification HTML, CSS, PDF, Typst, and the preceding dataset export are then
retained as bounded binary assets in the companion website KG. The website
renderer can reproduce the published files after the sources have been deleted.
The spec records its pinned input revision before packaging its generated
artifacts; the companion site's later revision additionally includes those
artifacts. Both plans and their provenance remain in the same dataset.

## Showcase gallery

The [gallery](../showcases.md) contains the six executable showcase fixtures.
Its registry is `examples/showcases.ttl`: each `ga:Showcase` has a title,
description, source, pipeline kind, ordering, and declared HTML/PDF outputs.
The project enables the registry through `ga:showcasesSource "../examples"` in
`docs/grapharch.ttl`.

The CLI builds two independent fixtures concurrently, then specialized
published-artifact collectors retain their HTML, CSS, Typst, PDFs, and dataset
exports in bounded KG chunks. The website plan selects those resources explicitly as `ga:asset` outputs. The
renderer restores the artifacts and checks their byte counts and SHA-256 digests. Gallery cards and sandboxed live
previews are generated from the showcase records in the pinned KG.

The RDF 1.2 fixture declares one expected source diagnostic. The gallery displays
that diagnostic state; unexpected diagnostics fail the build. The gallery's
integration test deletes its copied documentation and example sources, exports
and restores the KG, and checks the resulting HTML previews and PDF downloads.

## Project repository

The header's repository link comes from `ga:repository` on the project resource.
For a GitHub URL, the renderer displays the GitHub icon with an accessible label.
The template contains no project-specific repository URL.

## Inspect the documentation graph

Save a query such as this to a `.rq` file, then run
`cargo run -- query your-query.rq docs/.grapharch/output/documentation.nq`:

```sparql
PREFIX ga: <https://ekgf.org/ontology/grapharch#>
SELECT DISTINCT ?topic ?example ?language WHERE {
  GRAPH ?graph {
    ?topic a ga:Topic ; ga:example ?example .
    ?example ga:language ?language .
  }
}
```

The publication manifest records its input revision, plan, target, and owned
artifacts. The integration test exports and restores the KG before rendering,
checks the full repository documentation build, and tests invalid links and
artifact ownership.

## Current boundaries

Discovery supports Markdown pages and UTF-8 Turtle/text downloads. Hidden and
underscore-prefixed directories are excluded. The current limits are 256 source
files, 256 page/download resources, 16 MiB of selected content, and 512 output
artifacts. Showcase collection permits up to 16 declared fixtures and 128
published artifacts, with a 32 MiB limit per artifact and a 128 MiB total budget.
Binary content is streamed through 48 KiB chunks. These are enforced budgets,
not performance measurements.

The website renderer publishes a responsive static site and a companion
PDF built from the same pinned publication plan. The download uses a filename
such as `ekgf-grapharch-0.2.41.pdf` when the version is known, or
`ekgf-grapharch.pdf` without a version. Websites without a repository use the
project title. A name with a version changes with every release, so the website
also has a copy without the version, unless a page or file of yours has that
name. Link to `ekgf-grapharch.pdf` from elsewhere: it is always the newest PDF. The PDF icon in the header opens the file in a new tab, in the
browser's PDF viewer; the small arrow beside it downloads the file. Both
artifacts publish together after the PDF compiles successfully.

The companion PDF's title page shows the project's description as its
subtitle, taken from the package manifest (`Cargo.toml`, `package.json` or
`pyproject.toml`), else the forge description, else the README's first
paragraph of prose, and is left out when none exists. Below it, in small type,
are the version (the package version or latest release tag) and the date of the
documented commit. The contents list chapters and their sections; set
`ga:tocDepth` (an `xsd:integer` from 1 to 8) on the target or profile, or on a
site overlay, to list more levels:

```turtle
<urn:example:overlay> a ga:SiteOverlay ;
    ga:tocDepth "3"^^xsd:integer .
```

Each page's headings keep their nesting, and a page's leading title heading
becomes its chapter heading. A repository licence is never part of the main
matter: it is the last page of the website and an appendix of the PDF, typeset
as justified notice text in the theme's notice style.


## EKGF website presentation

GraphArch's own documentation selects the EKGF website theme in its source
publication profile:

```turtle
doc:profile a ga:Profile ; ga:theme ga:EkgfTheme .
```

The theme uses the EKGF graph mark, OMG identity, indigo and orange palette,
and locally bundled Roboto font. Its identity credits and font license ship
with the generated website. It does not fetch fonts or logos while readers
browse the site. Other websites retain their default presentation unless they
select this theme; specification and PDF authority branding remain separate.


## Independent website navigation

For a documentation site, select `ga:layout "documentation"` on its profile.
The layout keeps site identity, section navigation, a page tree, and the local
heading outline distinct; `ga:theme ga:EkgfTheme` independently selects EKGF branding.

A profile can select one `ga:Navigation` for each `ga:navigationRegion`:
`"primary"`, `"sidebar"`, or `"footer"`. Each tree contains identified
`ga:navigationEntry` occurrences. An occurrence has its own `ga:order`, optional
`ga:parentEntry`, and optional `dct:title` label. It refers to a `ga:page` or a
`ga:url`. A section without a destination must have children and a title.
Parent entries must belong to the same tree.

A `ga:url` is either an absolute `http`, `https` or `mailto` URL, or a URL
relative to the website root, such as `spec/main/` for a publication deployed
beside the website. GraphArch links a relative URL relative to each page, so it
keeps working wherever the hosting profile mounts the site; the definitions
never name the deployment location. A leading slash would bypass that mount
and is rejected, as are backslashes, parent (`..`) segments and any target
that resolves outside the website root. `ga:headerLink` entries follow the
same rules, without `mailto`.

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .

<urn:profile> ga:layout "documentation" ; ga:navigation <urn:sections> .
<urn:sections> a ga:Navigation ; dct:title "Sections" ;
    ga:navigationRegion "primary" ;
    ga:navigationEntry <urn:introduction>, <urn:concepts>, <urn:specification> .
<urn:introduction> a ga:NavigationEntry ; ga:order 1 ;
    dct:title "Introduction" ; ga:page <urn:home> .
<urn:concepts> a ga:NavigationEntry ; ga:order 2 ;
    dct:title "Concepts" ; ga:page <urn:concept-page> .
<urn:specification> a ga:NavigationEntry ; ga:order 3 ;
    dct:title "Specification" ; ga:url "spec/main/" .
```

For existing content, an entry can use `ga:sourcePath "index.md"` instead of
`ga:page`: GraphArch resolves the source-relative path to the collected page
identity before planning. This avoids adding identifiers to every source file.
A missing page or a combination of source path and explicit destination is an
error. The resolved identity is retained in the graph.

Set `grapharch.subject: urn:home` in the home Markdown frontmatter to give its
page that identity. The same page can appear in another tree or twice in the
same tree with different entry identities and labels. This does not duplicate
its content or change the PDF reading order. `ga:headingAnchor` on an entry
selects an existing heading on its destination page. Explicit entries can link
to pages excluded from automatic navigation with `nav_exclude`.

`ga:layout "sectioned"` is the alternative for a single site whose primary
tabs partition its own pages. It derives each tab's sidebar from page
ownership, so it refuses an independent sidebar tree, and a tab cannot point to
another website. Several websites that share one primary navigation, where
entries lead to sibling sites with `ga:url`, therefore use the `documentation`
layout with explicit primary and sidebar trees.

### Link sibling websites

Sites of one family often link each other's repositories, for example
`https://github.com/example-org/models/blob/main/docs/guide/intro.md`. Declare
the family once, as an RDF list on the profile, and such links lead to the
sibling website instead:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:profile> ga:siteRegistry ( <urn:records-site> <urn:models-site> ) .
<urn:records-site> a ga:RegisteredSite ;
    ga:repository <https://github.com/example-org/records> ;
    ga:url "https://example-org.github.io/records/" .
<urn:models-site> a ga:RegisteredSite ;
    ga:repository <https://github.com/example-org/models> ;
    ga:url "https://example-org.github.io/models/" ;
    ga:contentSource "docs" ; ga:gitRef "main" .
```

A link to a registered repository leads to its site's home. A link to a
Markdown file beneath `ga:contentSource`, at `ga:gitRef` when declared, leads to
the page published from it, keeping its fragment. For the site's own repository
the page must also exist in this build. Source files, directories, issues,
files outside the content directory and other references stay on the code host.
A shared definitions generator can emit the same registry for every site.
The generated repository footer lists the other registered websites in a
**Related sites** column, under their `dct:title` or else their repository
path; `ga:relatedSitesTitle` on the profile renames it. A zero-configuration
build takes the registry from a [site overlay](site-overlays.md).

A registry holds up to 4096 websites; the **Related sites** column lists the
first 64.

#### Link terms across sites

A registered website also documents the terms of the namespaces it declares
with `ga:termNamespace`, an absolute HTTP(S) IRI ending in `/` or `#`:

```turtle
<urn:fnd-site> a ga:RegisteredSite ;
    ga:repository <https://github.com/example-org/fnd> ;
    ga:url "https://example-org.github.io/fnd/" ;
    ga:termNamespace "https://spec.example.org/fnd/" .
```

A term IRI in such a namespace, such as
`https://spec.example.org/fnd/Relations/Relations/hasName` shown as a
superproperty, links to the term on that website through its
[IRI resolver route](chapters.md#stable-routes), which leads to the page
of the ontology named by the term's namespace and keeps the term anchor:
`https://example-org.github.io/fnd/iri/spec.example.org_fnd_Relations_Relations/#term:hasName`.
This holds when the ontology's IRI is the namespace of its terms, as in
FIBO, LCC and most W3C vocabularies. The longest matching namespace wins, and
one namespace may be mapped once. Any other HTTP(S) term IRI links to the
IRI itself; only IRIs of other schemes, such as `urn:`, stay plain code.

A `"footer"` tree renders as columns: each top-level entry heads a column that
lists its descendants, and a top-level link without descendants is a column of
its own. In the repository layout the tree replaces the generated
Documentation, Repository and Resources columns. A tree without entries fails
the build with an error naming its region.

Configured trees replace automatic navigation only in their selected regions.
Existing page-derived navigation still applies when no explicit sidebar tree is
selected. Entry destinations must be selected pages, anchors must exist, sibling
orders must be distinct, and cycles are errors. Trees are limited to 512 entries
and sixteen levels. Navigation is retained in the documentation graph, so restored
publications do not need the original Markdown or configuration files.

This is the shared navigation/layout foundation for MkDocs migration, not yet
an importer for arbitrary MkDocs plugins or complete feature parity. Authored
content remains the source; generated site files do not belong in source repos.


### Reuse directory navigation hints

A `documentation-navigation` collector reads existing `.pages.yaml` files into
these navigation trees. This supports ordered Markdown/directory entries,
label-to-path entries, directory titles, hidden sections, and `...` expansion.
Directory `index.md` pages become their section's destination rather than a
repeated child entry. The original files remain authoritative; no MkDocs runtime
or generated navigation file is needed. For example, with `docs/` as the website
source root:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:project> ga:collector <urn:directory-navigation> .
<urn:directory-navigation> a ga:CollectorUse ;
    ga:collectorType ga:DocumentationNavigationCollector ; ga:source "." ;
    ga:navigationProfile <urn:profile> .
```

The collector retains the navigation source text and digest in the KG and
produces independent primary/sidebar tree membership. It resolves the page
paths through the same page bindings as explicit RDF navigation. Other MkDocs
plugins, content syntax extensions and executable Python hooks are separate
capabilities; this collector does not execute them.

Documentation website builds infer absent page titles from the first Markdown heading, then the filename. An explicit frontmatter title remains authoritative and invalid frontmatter still fails collection.

Exclude generated files or legacy host instructions from automatic source discovery using project-owned relative paths:

```turtle
<urn:project> ga:excludeSourcePath "generated-diagrams", "CNAME" .
```

Each path must be relative to the documentation root without traversal or symlinks. Excluded generated output need not exist in a clean checkout. Directory exclusions cover their subtrees; `ga:excludeSourcePath` is exact path selection. Definitions are retained before discovery, so these hints are included in provenance and apply before the source budget. Explicit navigation to an excluded page still fails rather than silently dropping the link.

To exclude a file name or a directory name wherever it occurs, use a glob:

```turtle
<urn:project> ga:excludeSourcePattern "**/AGENTS.md", "**/tests/" .
```

A single `*` stays within one path segment and `**` spans directories, so
`**/AGENTS.md` matches that file at the root and at any depth. A trailing slash
restricts a pattern to directories: `**/tests/` excludes every directory named
`tests` and everything beneath it, but not a page named `tests.md`. Patterns are
relative to the documentation root and may not start with `/` or contain `..`.
Exact paths and patterns share one budget of 64 exclusions.

### Repository-aware discovery

Every automatic discovery (the zero-configuration `grapharch build`, website
pages and ontology families) uses one walker. It honours the ignore files the
repository already maintains: `.gitignore` at every level,
`.git/info/exclude`, the global Git excludes file, `.ignore`, and a
GraphArch-only `.grapharchignore` in the same syntax. They apply whether or not
a `.git` directory exists, so a `git archive` copy or a CI tarball selects the
same sources as the clone. Hidden and `_`-prefixed names are skipped and
symbolic links are never followed.

A website has the same Data and Code chapters with a `ga:Project` as without
one: RDF and OWL files in every supported format, data files such as CSV and
JSON, schemas, Python code, and Rust files outside a Cargo package. Leave files
out with `ga:excludeSourcePattern`, or a whole chapter with `ga:omitChapter`.

`.dockerignore`, `.npmignore` and similar files are deliberately not read: they
describe what to leave out of a container or package, and documentation is
usually exactly what they leave out. Use `.grapharchignore` for
documentation-specific exclusions.

Some files are skipped by default because no repository means to publish them:
agent instructions (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), planning and status
notes (`PLAN.md`, `TODO.md`, `*_STATUS.md`), forge templates, test fixtures
(`tests/` and `__tests__/` at any depth, `test/` at the root, `fixtures/`,
`testdata/`, `test_data/`, `__snapshots__/`, and RDF beneath `spec/`),
dependencies (`node_modules/`, `.venv/`) and build output at the discovery root
(`target/`, `dist/`, `build/`, `output/`, `vendor/`, `venv/`). A documentation
directory such as `docs/process/build/` is never treated as build output.
[Scripts and tests outside a package](chapters.md) have no page under Code
either. Bring any of them back with a glob:

```turtle
<urn:project> ga:includeSourcePattern "**/AGENTS.md", "tests/**", "scripts/**" .
```

An inclusion overrides only the defaults; ignore files and authored exclusions
still apply. A page that explicit navigation names (MkDocs `nav`, `SUMMARY.md`,
`.pages`) is always collected, even where a default exclusion would skip it. Discovery selects at most 16,384 sources. Raise or lower that with
`ga:maxDiscoveredSources` (`--max-sources` for `grapharch build`); the
files beyond it are left out and reported as one `too-many-source-files`
[quality issue](build-policy.md).

### Repository metadata

Every zero-configuration build discovers the repository it documents and records
it in the documentation graph (`documentation.nq`):

- **Git**, read without changing the work tree: the head commit, the default
  branch (the origin's `HEAD`, else the checked-out branch), the tag with the
  highest semantic version, whether the work tree is dirty, the first and last
  commit dates, and the `origin` remote normalized to its forge, owner and
  repository. Commit authors stay in the existing Git provenance.
- **The forge** (GitHub or GitLab): description, homepage, topics, SPDX
  license, visibility, the archived flag, stars, the latest release and whether
  discussions are enabled. GraphArch asks the API (`GITHUB_API_URL` and
  `GITHUB_TOKEN`, or `CI_API_V4_URL` and `GITLAB_TOKEN`, when set) with two
  requests per repository. The answer is recorded per repository and commit in
  `$XDG_CACHE_HOME/grapharch/forge` (else `~/.cache/grapharch/forge`), so a
  rebuild of the same commit reads recorded input rather than live data.
  `--offline` uses a recorded answer and never asks; pinned showcase builds do
  neither. An unreachable
  forge or a refused request never fails the build: it falls back to Git and
  manifest metadata and records a quality issue.
- **Package manifests**, parsed and never executed: `Cargo.toml` (with
  workspace members and inherited `[workspace.package]` fields),
  `pyproject.toml` (PEP 621, else Poetry), `package.json` (with npm and pnpm
  workspaces) and `go.mod`. An unparseable manifest is a diagnostic, not a
  failure.

Without a `.git` directory, as in a `git archive` copy, the manifest's
`repository` URL identifies the forge.

The model uses DOAP for the software project, its Git repository and releases,
schema.org for versions, dates, keywords and the discussion URL, and SPDX
license IRIs; `ga:softwareProject` links the documentation project to it and
each manifest package is a `ga:CodePackage` (see `repository.ttl`). The site
takes its title from the package or repository name. Documentation contains
the introduction and guides. A separate Repository tab opens an overview of
four topic pages: Releases, Packages & downloads, Licensing & copyright, and
Contributing. [Chapters](chapters.md) describes every tab.

The Releases page shows the root package version, the shared workspace version,
or the highest reachable release tag at or before the documented commit. A
forge's latest release is not substituted for a pinned revision. The generator
version is credited separately in the footer with the generation date.
Conventional README sections and license/contribution documents are retained in
the graph and presented in their canonical topic, rather than repeated in the
sidebar, overview facts box and badge strip. See the
[repository collector](../collectors/repositories.md#repository-documents-and-package-listings)
for recognized inputs and evidence limits.

Each page collected from a Git work tree also records its newest and oldest
change at the build commit (`ga:PageRevision` with `dct:modified`,
`schema:author` and `dct:created`), found by one bounded walk over
first-parent history; the website shows "Last update" and "Created" as
relative times, with the date in a tooltip. Sources without Git history show
no date.

### References and links

Every link in an authored page goes through one classifier before rendering.
It records how the reference was written (`ga:referenceForm`: fragment,
relative, root-relative, absolute, scheme-relative, contact or other scheme)
and decides what it points at (`ga:referenceKind`): a page (anchors are checked
against its headings), an anchor, an asset, a diagram source, a repository file
that is not a page, a forge issue, pull request, commit, release or discussion,
a sibling site, an absolute link into this site, a badge, an external location,
or nothing. Links in Markdown descriptions held in RDF (`markdownDescription`) are recorded
too, with the described subject as their source. Each decision is published as a `ga:Reference` in the site's
`references.nq`, and a zero-configuration build adds them to `documentation.nq`
for backlink and broken-link queries.

The links of [the pages of things](chapters.md#a-page-for-every-thing) repeat the
statements of RDF files that the website publishes as they are. A record for each
would make `references.nq` most of a website with thousands of things, so only the
links of these pages that need attention have one, such as a broken link.

A relative link to a repository file that is not a page goes to the file on the
forge at the collected commit, `<repository>/blob/<commit>/<path>`
(`/-/blob/` on GitLab), or at `HEAD` for a copy without Git. A link that would
leave the repository is broken. So is one to a file that does not exist; the issue
names the file that is meant when only one can be: the one whose path ends with
the path as written, or else the one of that name. When a link leads to a
specification of the website that could not be built, the issue names that target
instead. Badge images (shields.io, docs.rs, Codecov and similar) are linked, never
downloaded, so they can never fail a build.

A broken reference renders as its text and is reported as an
`unresolved-reference` quality issue; raw HTML in Markdown is dropped, keeping
its Markdown content, with a `raw-html-dropped` issue. Markdown headings that
skip a level, such as `##` followed by `####`, keep their authored levels on the
website, while the PDF outline places each such heading one level below its
nearest shallower heading, with a `markdown-heading-level-skipped` issue. The
[build policy](build-policy.md) decides whether issues fail the build: `--strict` fails after publishing,
and `--fail-fast` stops at the first one.

To link repository files from a configured publication, or to point them at a
different location, declare the repository's HTTPS browse location:

```turtle
<urn:project> ga:sourceLinkBase <https://github.com/example/project> .
```

A relative link to an uncollected file then renders as
`https://github.com/example/project/blob/<commit>/<path>`, where `<commit>` is
the commit the build collected and `<path>` is resolved from the linking page.
A fragment such as `#L10` is kept. Collection records the commit and the
documentation root's directory in the repository as a `ga:SourceCheckout`, so
rendering needs no access to the checkout. This is a separate setting from
`ga:repository`, which only adds the header's source link.

A repository can keep authored pages in `docs/` and RDF dependencies in `metadata/`. Pass the repository as `--source`, set `ga:contentSource "docs"` on the project, and configure collectors relative to the repository root (for example `ga:source "metadata/model.ttl"`). Page routes stay relative to `docs/`. The directory navigation collector should use `ga:source "docs"` too. Source exclusions remain relative to the content directory.

For snippets stored outside the authored page tree, declare explicit additional
source directories on the project, for example `ga:includeRoot "."` alongside
`ga:contentSource "docs"`. Paths are relative to the project root, remain within
it, and are limited to eight directories. Included source text and its provenance
are retained in the graph; rendering does not read those directories.

A documentation site can give an individual authored page the same landing-page
presentation as a project site using `grapharch: {hero: landing}` (or
`hero: introduction`) in its frontmatter. The page keeps the shared community
header and footer; other pages retain their documentation navigation. Existing
`feature_sections`, `resource_sections`, `panel_sections`, and `card_icons`
hints select how ordinary Markdown sections are presented. No second theme or
copy of the page's prose is needed.

A landing hero can place an [illustration](../collectors/images.md) next to its
copy. Put one semantic figure after the title, introduction and actions, just
before the first section heading. At narrow widths the figure follows the
copy. The figure can use a retained [Fletcher diagram](../collectors/fletcher.md).

`hero_image` gives the hero a background image URL, for example
`grapharch: {hero: introduction, hero_image: https://images.example.org/a.jpg}`.
The image is subject to the [remote image allowlist](../collectors/images.md#remote-images).
Material's page `icon` (such as `icon: material/eye`) puts that bundled icon in
the hero. The EKGF documentation theme presents an introduction hero as
Material's theme card banner, inside the documentation layout.
