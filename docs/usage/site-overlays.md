---
title: Refine a zero-configuration site
parent: Usage
nav_order: 2
permalink: /usage/site-overlays/
grapharch:
  subject: urn:grapharch:docs:usage:site-overlays
---
# Refine a zero-configuration site

`grapharch build` publishes a repository without any configuration: the
Documentation, Code, Data and Repository header tabs, each section's
generated sidebar and the
column footer all come from the repository itself. A **site overlay** adds to
that website instead of replacing it. It suits a family of repositories, each
publishing its own site, that share a brand colour and link to one another.

## Declare an overlay

Put one `ga:SiteOverlay` in `.grapharch/grapharch.ttl`. The first
`grapharch build` or `grapharch serve` creates that file with examples in
comments. A root `grapharch.ttl` or `project.ttl` and `.grapharch/project.ttl`
work too, but only one of them may configure the website. The overlay needs no `ga:Project`, `ga:Target`, `ga:Scope` or
profile; the generated website keeps its own.

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .

<urn:example:overlay> a ga:SiteOverlay ;
    ga:theme <urn:example:brand> ;
    ga:siteRegistry ( <urn:example:records> <urn:example:models> ) ;
    ga:excludeSourcePath "drafts" ;
    ga:excludeSourcePattern "**/NOTES.md" ;
    ga:disableRenderer ga:OwlClassDiagramRenderer .

<urn:example:brand> a ga:Theme ;
    ga:baseTheme ga:RepositoryTheme ;
    ga:accent "#0b6e4f" ;
    ga:linkColor "accent" .

<urn:example:records> a ga:RegisteredSite ; dct:title "Records" ;
    ga:repository <https://github.com/example-org/records> ;
    ga:url "https://example-org.github.io/records/" .
<urn:example:models> a ga:RegisteredSite ; dct:title "Models" ;
    ga:repository <https://github.com/example-org/models> ;
    ga:url "https://example-org.github.io/models/" ;
    ga:contentSource "docs" ; ga:gitRef "main" .
```

`grapharch build --offline --strict .` then publishes the same website as
without the file, with these statements layered on top:

| Statement | Effect |
| --- | --- |
| `ga:theme` | Theme tokens such as `ga:accent` and `ga:linkColor` restyle the generated layout. Any catalogue lineage works. A theme with the generated website's layout (`ga:RepositoryTheme`, the default, `ga:ReaderTheme`, `ga:SpecificationTheme` or `ga:OverviewTheme`) restyles it; a theme with its own layout, such as `ga:EkgfProjectTheme`, brings its header, footer and brand, lays out the [project pages](chapters.md#a-project-home-page) in its project layout, and gives the generated chapters (Documentation, Code, Data, Spec, Repository) the standard sidebar body. |
| `ga:siteRegistry` | Links into a registered repository lead to its website, as described in [Link sibling websites](self-hosting.md#link-sibling-websites). The footer gains a **Related sites** column listing the first 64 registered websites other than this one, by `dct:title` or repository path; `ga:relatedSitesTitle "…"` renames the column. A site's `ga:termNamespace` links term IRIs in that namespace to its term pages, as described in [Link terms across sites](self-hosting.md#link-terms-across-sites). |
| `ga:filePermalink [ ga:sourcePath "…" ; ga:permalink "…" ]` | Pins the route of one RDF file's page; see [Stable routes](chapters.md#stable-routes). |
| `ga:excludeSourcePath`, `ga:excludeSourcePattern` | Discovery skips an exact file or directory subtree, or every match of a glob, relative to the repository root. They also scope the RDF reference to the files that remain. |
| `ga:maxReferenceSubjects 20000` | An optional guard on the RDF reference: it documents named typed subjects in source path order up to the bound, and reports the rest as one `reference-subjects-omitted` quality issue that counts them. Without it every subject is documented. `grapharch build --max-subjects` sets the same bound and takes precedence. |
| `ga:maxSourcePrefixes 2000` | Raises or lowers the limit on distinct prefix bindings (a prefix and its namespace) in the RDF source files: 1024 by default, at most 16384. A binding counts once, however many files repeat it. A build over the limit fails with the count and the files that add the most. A configured `ga:Project` takes the same property. `grapharch build --max-prefixes` sets the same limit and takes precedence. |
| `ga:disableRenderer ga:OwlClassDiagramRenderer` | Collected RDF is still documented, but without class diagrams. Native OWL diagrams require neither PlantUML nor Java even when enabled. The generated ontology specifications omit them too. |
| `ga:disableRenderer ga:TypstRenderer` | No PDF is published: no companion PDF of the website, no PDF of a generated ontology specification, and no download link to either. It overrides `ga:pairedPdf` and every other PDF setting, and suits a large vocabulary whose PDF would dominate the site's size. |
| `ga:edition "draft"` | Sets the edition in the names of the PDFs of specifications that [publication definitions](#select-publication-definitions) declare, instead of the one from the branch, pull request or tag; `default` asks for none. See [How a build finds its edition](publication-families.md#how-a-build-finds-its-edition). A value that is not a slug is reported as `invalid-edition` and not used. |
| `ga:footerGroup` | Adds a titled column, with a `dct:description` or `ga:footerLink` entries, after the generated footer columns. |

Every theme token, brand mark, favicon, title, tagline and footer addition is
listed in [Customising the standard theme](standard-theme.md).

## Replace one region

The overlay is the generated target's profile, so it can also replace a single
generated region with a `ga:navigation` tree for that `ga:navigationRegion`.
Regions it does not declare stay generated:

- `"primary"` replaces the Documentation tab; the Code and Data tabs follow
  it, then the Repository tab;
- `"sidebar"` replaces the generated Guides tree of the Documentation chapter;
  the Code and Data sections keep their own sidebars;
- `"footer"` replaces the Documentation, Repository and Resources columns.
  Each top-level entry heads a column listing its descendants. The Related
  sites column and `ga:footerGroup` columns follow.

A navigation tree without entries fails the build and names its region.
A `ga:siteFooter` replaces the whole footer, as on any profile.

## Select publication definitions

A build finds publication definitions by content and lists their
specifications in the [Spec chapter](chapters.md#spec). When several
files each declare a `ga:Project`, such as one per branch, name the ones to
publish with `ga:definitions`, by path relative to the source root. Further
branches become versions of a specification only when the overlay declares
them with `ga:specificationVersion`, as described in
[Versions](chapters.md#versions).

## What an overlay cannot contain

An overlay keeps the zero-configuration scope and target, so a `ga:Scope` or
`ga:Target` beside it is an error, as is a second overlay. A file that declares
neither an overlay nor a `ga:Project`, for example only a `ga:Theme`, fails
with a message naming `ga:SiteOverlay`. An overlay applies to Markdown and RDF
repositories; an MkDocs or mdBook source tree is built from its own
configuration.

A configuration with a `ga:Project` is a complete publication: it declares
targets, scopes and profiles, and the configured pipeline builds it without the
generated repository chrome. Its target needs a `ga:scope`; the error says so
and points to the overlay when the intent was only to refine the generated
website.
