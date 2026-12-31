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
column footer all come from the repository itself. **Hints** in RDF add to
that website instead of replacing it: its title, its address, its theme, what
to leave out.

## Say what you want

Describe the website with one `ga:Project` in `.grapharch/grapharch.ttl`. The
first `grapharch build` or `grapharch serve` creates that file with examples in
comments. The project needs no targets, scopes or profiles, and no IRI of its
own; the generated website keeps its own.

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .

[] a ga:Project ;
    dct:title "Harbour" ;
    ga:publicationUrl <https://example-org.github.io/harbour/> ;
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

The home page can say the most common of these in its frontmatter:

```yaml
---
grapharch:
  site:
    title: Harbour
    url: https://example-org.github.io/harbour/
    exclude: [drafts, "**/NOTES.md"]
---
```

`exclude` takes one value or a list. A value with `*`, `?`, `[` or `{`, or with a
slash at its end, is a pattern like that of `ga:excludeSourcePattern`; any other
is an exact path.

`grapharch build --offline --strict .` publishes the same website as without the
statements, with these layered on top:

| Statement | Effect |
| --- | --- |
| `ga:theme` | Theme tokens such as `ga:accent` and `ga:linkColor` restyle the generated layout. Any catalogue lineage works. A theme with the generated website's layout (`ga:RepositoryTheme`, the default, `ga:ReaderTheme`, `ga:SpecificationTheme` or `ga:OverviewTheme`) restyles it; a theme with its own layout, such as `ga:EkgfProjectTheme`, brings its header, footer and brand, lays out the [project pages](chapters.md#a-project-home-page) in its project layout, and gives the generated chapters (Documentation, Code, Data, Spec, Repository) the standard sidebar body. |
| `ga:siteRegistry` | Links into a registered repository lead to its website, as described in [Link sibling websites](self-hosting.md#link-sibling-websites). The footer gains a **Related sites** column listing the first 64 registered websites other than this one, by `dct:title` or repository path; `ga:relatedSitesTitle "…"` renames the column. A site's `ga:termNamespace` links term IRIs in that namespace to its term pages, as described in [Link terms across sites](self-hosting.md#link-terms-across-sites). |
| `ga:unofficialCopyOf` | Every page says that the website is an unofficial copy of a work, and links to the official version; see [Say that it is a copy](#say-that-it-is-a-copy). |
| `ga:filePermalink [ ga:sourcePath "…" ; ga:permalink "…" ]` | Pins the route of one RDF file's page; see [Stable routes](chapters.md#stable-routes). |
| `ga:excludeSourcePath`, `ga:excludeSourcePattern` | Discovery skips an exact file or directory subtree, or every match of a glob, relative to the repository root. They also scope the RDF reference to the files that remain. |
| `ga:maxReferenceSubjects 20000` | An optional guard on the RDF reference: it documents named typed subjects in source path order up to the bound, and reports the rest as one `reference-subjects-omitted` quality issue that counts them. Without it every subject is documented. `grapharch build --max-subjects` sets the same bound and takes precedence. |
| `ga:maxSourcePrefixes 2000` | Raises or lowers the limit on distinct prefix bindings (a prefix and its namespace) in the RDF source files: 1024 by default, at most 16384. A binding counts once, however many files repeat it. A build over the limit fails with the count and the files that add the most. A configured `ga:Project` takes the same property. `grapharch build --max-prefixes` sets the same limit and takes precedence. |
| `ga:publishedSeparately "gallery/"` | Names a folder beneath the website's address that something else publishes, so that links to it are not reported. See [Links to the website's own address](project-websites.md#links-to-the-websites-own-address). |
| `ga:disableRenderer ga:OwlClassDiagramRenderer` | Collected RDF is still documented, but without class diagrams. Native OWL diagrams require neither PlantUML nor Java even when enabled. The generated ontology specifications omit them too. |
| `ga:disableRenderer ga:TypstRenderer` | No PDF is published: no companion PDF of the website, no PDF of a generated ontology specification, and no download link to either. It overrides `ga:pairedPdf` and every other PDF setting, and suits a large vocabulary whose PDF would dominate the site's size. |
| `ga:edition "draft"` | Sets the edition in the names of the PDFs of specifications that [publication definitions](#select-publication-definitions) declare, instead of the one from the branch, pull request or tag; `default` asks for none. See [How a build finds its edition](publication-families.md#how-a-build-finds-its-edition). A value that is not a slug is reported as `invalid-edition` and not used. |
| `ga:footerDescription false` | The generated footer names the project without its description; see [Footer](project-websites.md#footer). |
| `ga:footerGroup` | Adds a titled column, with a `dct:description` or `ga:footerLink` entries, after the generated footer columns. |
| `ga:footerNote` | Adds a line of inline Markdown at the bottom of the footer, with every theme; see [Footer](project-websites.md#footer). |

A theme without a `ga:baseTheme` refines the standard theme.

Every theme token, brand mark, favicon, title, tagline and footer addition is
listed in [Customising the standard theme](standard-theme.md).

## Say that it is a copy

A website or document can publish a copy of what somebody else publishes
officially, such as a standard. `ga:unofficialCopyOf` names the official work by
its web address, and `ga:publisher` says who made the copy:

```turtle
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

[] a ga:Project ;
    ga:publisher <urn:example:forum> ;
    ga:unofficialCopyOf <https://www.example.org/spec/Tides/> .

<urn:example:forum> a artgov:Authority ;
    rdfs:label "Harbour Forum"@en ; artgov:authorityAcronym "HF" .

<https://www.example.org/spec/Tides/> dct:title "Tides"@en ;
    dct:publisher <urn:example:standards> .
<urn:example:standards> a artgov:Authority ;
    rdfs:label "Harbour Standards Group"@en ; artgov:authorityAcronym "HSG" .
```

Every page of the website, of a specification and of a PDF then shows:

> Convenience copy of Tides, made by HF. Official version:
> example.org/spec/Tides, published by Harbour Standards Group (HSG).

On the page of an ontology, the link leads to the official version of that file:
its `dct:source`. State it in the project's own definitions, so that the copy
stays as its publisher wrote it:

```turtle
<https://www.example.org/spec/Tides/Berths/>
    dct:source <https://www.example.org/spec/Tides/1/Berths.ttl> .
```

Without such a statement, the `dct:source` in the file itself counts. Without
one, or with several, the link leads to the official work. The build stops when the title, the publisher or the maker
is missing, because the banner would then say less than readers need.

## Where hints count

Hints count in every RDF file that the build finds, and the build lists the
files whose hints it uses. A `ga:SiteOverlay` makes the same statements as a
`ga:Project` without targets.

- **The project's own definitions** are every RDF file in `.grapharch/`, a
  `grapharch.ttl` or `project.ttl` beside that directory, and the files that
  one of these names with `ga:definitions`. They may state anything.
- **Any other RDF file** can describe the website and turn parts of it off.
  It may be a copy of somebody else's ontology, so it cannot name collectors,
  read outside the repository, run a tool, choose where output goes or state
  the `ga:edition` of the build. A statement that does not count there is an
  `unusable-grapharch-hint` issue.
- **The home page** is the `README.md` or `index.md` of the directory, or the
  page with `permalink: /`. On any other page, `grapharch: site:` is an
  `unusable-grapharch-hint` issue. RDF counts before the home page.

A repository inside this one, such as a Git submodule, describes its own
website, so its hints count only when `ga:definitions` names the file. Files
that a build leaves out by default, such as ignored files, `vendor/` and test
fixtures, hold no hints either.

When two files state different values, the project's own definitions count,
and then the first file by path. A website target of a project counts before
the project itself. A website target beside specifications is this website only
when it contains them (`ga:containsTarget`); otherwise it is a separate output.
Of several websites that remain, one that states its address counts before one
that doesn't. The other value is reported with both files. Exclusions,
footer groups, footer notes and other statements that can be made several times add up.
When several files outside `.grapharch/` each describe a project, none of them
is used, and a `competing-grapharch-projects` issue names them. A file there
that cannot be used is an `unreadable-grapharch-hints` issue, and the build goes
on without it.

A file that only configures GraphArch is no page of the website. If a file
outside the project's own definitions also describes something else, such as a
class, the website publishes that part, without the GraphArch resources and what
they name with a GraphArch property, such as a publisher.

The project's own definitions must be right: a file that cannot be read, or two
different projects, end the build with the names of the files. Otherwise it
would publish another website than the one you asked for.

`ga:collector` in the project's own definitions adds sources to those that the
build finds.

A statement about the website that has no effect is an
`unusable-grapharch-hint` issue too, with its file and the place where it does
belong. Examples are `ga:conformanceLanguage` on a website target instead of a
specification, and `ga:contentSource`: a website is made from the whole
directory, and `ga:excludeSourcePath` leaves files out. What a project or profile
states for its specifications as well is not reported.
A `ga:excludeSourcePath` with nothing at its path is reported, unless a `.gitignore`
file names it: build output need not exist. A `ga:excludeSourcePattern` can match
nothing, since it is a rule for later files too.

## Refine a site of another tool

Hints refine an imported [MkDocs](mkdocs.md) site, [mdBook](mdbook.md) or
Docusaurus site in the same way. The configuration of the tool is what the
website has where no hint says otherwise:

- **A hint replaces a value of the tool**, such as its title, address,
  repository or navigation, without an issue. A `ga:navigation` replaces the
  tool's navigation as a whole. Exclusions and other statements that can be made
  several times add to those of the tool.
- **A theme refines the imported theme**, property by property. One that names a
  `ga:baseTheme` starts from that theme instead, without the imported colours.
- **Exclusions start in the source directory** here too, such as `docs/drafts`
  and not `drafts`. An excluded page also leaves the tool's navigation, together
  with a section that becomes empty. An exclusion that matches no file of the
  website is an `unusable-grapharch-hint` issue.
- **The home page** is the `index.md` or `README.md` in the directory of the
  tool's pages. For an mdBook without a `README.md` it is the first chapter.
- **The tool decides which files are pages**, so `ga:contentSource`,
  `ga:homeSourcePath` and `ga:includeRoot` don't count. Change them in the
  configuration of the tool.
- **Some settings of the RDF reference don't count**: `ga:maxReferenceSubjects`,
  `ga:pdfGranularity` and `ga:pdfTermBound`. `ga:filePermalink` works for the RDF
  files among the pages of an MkDocs or mdBook site. A Docusaurus site has no
  pages of RDF files, so it doesn't count there.
- **No specifications are built** from a file that `ga:definitions` names. Its
  statements about the website do count.
- **A statement that doesn't count** is an `unusable-grapharch-hint` issue.

GraphArch never runs a Docusaurus configuration, so it can't read the title and
the address there. State them as hints: `dct:title` and `ga:publicationUrl`.

A `ga:Project` with a `ga:target` replaces the import altogether.

## Replace one region

A hint can also replace a single generated region with a `ga:navigation` tree for that `ga:navigationRegion`.
Regions that are not declared stay generated:

- `"primary"` replaces the Documentation tab; the Code and Data tabs follow
  it, then the Repository tab;
- `"sidebar"` replaces the generated Guides tree of the Documentation chapter;
  the Code and Data sections keep their own sidebars;
- `"footer"` replaces the Documentation, Repository and Resources columns.
  Each top-level entry heads a column listing its descendants. The Related
  sites column and `ga:footerGroup` columns follow.

A navigation tree without entries fails the build and names its region.
A `ga:siteFooter` replaces the whole footer except the project's own
`ga:footerNote` lines, as on any profile.

## Select publication definitions

A build finds publication definitions by content and lists their
specifications in the [Spec chapter](chapters.md#spec). When several
files each declare a `ga:Project`, such as one per branch, name the ones to
publish with `ga:definitions`, by path relative to the source root. Further
branches become versions of a specification only when its project names them
with `ga:contentRevision`, as described in [Versions](chapters.md#versions).

## A project with targets

A `ga:Project` in the project's own definitions that declares targets is a
complete publication: the configured pipeline builds its targets without the
generated repository chrome. Each target needs a `ga:scope`; the error says so.
A `ga:SiteOverlay` beside such a project is an error.

Definitions in `.grapharch/` that declare neither a project nor an overlay, for
example only a `ga:Theme`, fail with a message that says what is missing. An
MkDocs, mdBook or Docusaurus source tree is built from its own configuration,
which hints [refine](#refine-a-site-of-another-tool).
