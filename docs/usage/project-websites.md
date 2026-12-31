---
title: Project websites
parent: Usage
nav_order: 15
permalink: /usage/project-websites/
grapharch:
  subject: urn:grapharch:docs:usage:project-websites
---
# Project websites from Markdown

A website profile can select `ga:theme ga:EkgfProjectTheme` to publish a project
landing site with the EKGF identity, without documentation sidebars. The regular
`"ekgf"` style remains appropriate for documentation with a navigation rail.
Both styles generate static HTML, CSS, local fonts, and small navigation scripts;
there is no application framework or Node.js runtime in the published artifact.

```turtle
<urn:example:profile> a ga:Profile ;
    ga:theme ga:EkgfProjectTheme ;
    ga:headerLink <urn:example:specification> .
<urn:example:specification> dct:title "Specification" ;
    ga:url "spec/" ; ga:order 1 .
```

A relative `ga:url`, such as `spec/`, resolves from the website root on every
page and follows the hosting mount. Absolute `http` and `https` URLs link
elsewhere. Host-relative paths, backslashes and parent segments are rejected.

## Organization identity in the header

The header shell is the same for every theme; only its skin differs. Its
organization identity is RDF, declared on the profile or on a theme that the
profile's `ga:theme` lineage reaches, so a house theme carries it to every site
that selects it:

- `ga:brandLogo` places one `ga:BrandMark` at the start of the header;
- `ga:headerLink` entries follow it, those of the nearest theme declaring any
  first and then the profile's own;
- `ga:identityMark` adds up to four ordered marks after the search, colour
  scheme and repository controls, for example an umbrella organization;
- `ga:siteFooter` supplies the footer.

The profile's declaration replaces a theme's, except that header links of the
theme and the profile combine. The marks of the profile also replace those of
an [umbrella](#umbrellas). A `ga:BrandMark` has a `dct:title` (the
accessible name), a `ga:url`, a `ga:image` and optionally a `ga:wordmark` shown
beside the image. The image is a base64 SVG or PNG `data:` URL, published once
beside the pages, or an image URL following the header link rules.

```turtle
<urn:example:profile> ga:brandLogo <urn:example:brand> ;
    ga:identityMark <urn:example:umbrella> .
<urn:example:brand> a ga:BrandMark ; dct:title "Example" ;
    ga:wordmark "Example" ; ga:url "https://example.org/" ;
    ga:image "assets/logo.svg" .
<urn:example:umbrella> a ga:BrandMark ; dct:title "Umbrella Body" ;
    ga:url "https://umbrella.example/" ; ga:image "assets/umbrella.svg" ;
    ga:order 1 .
```

An empty list leaves out the marks that a theme or its umbrella has. The brand
logo stays:

```turtle
<urn:example:project> a ga:Project ; ga:theme ga:EkgfTheme ;
    ga:identityMark () .
```

A project with targets states this on its profile.

## Footer

Every website has one footer, rendered the same way on every theme: a row of
titled columns, a notes row, and the GraphArch credit with the provenance link
as the footer's last line. Themes only style it; the content is RDF. Without a
`ga:siteFooter`, the columns are generated (documentation, repository resources
and related sites) and followed by the profile's `ga:footerGroup` columns. A
`ga:SiteFooter`, declared on the profile or on a theme of its lineage, replaces
the columns.

The first column of the generated footer names the project, with its description
beneath: the `ga:tagline` or `dct:description` that the project declares, else
the description in the package manifest or on the forge, else the first
paragraph of the README. A description too long for the column ends in an
ellipsis. `ga:footerDescription false` on the profile or a `ga:SiteOverlay`
leaves the description out.

A `ga:SiteFooter` has:

- `ga:footerGroup`, up to six ordered columns, each with a `dct:title` and
  exactly one of a `dct:description` of inline Markdown, `ga:footerLink`
  entries (`dct:title`, `ga:url`, `ga:order`, an optional `ga:iconName`), or
  `ga:socialLinks true` for the website's social icons;
- `ga:footerLicense`, a licence badge with a `dct:title` and `ga:url`;
- `ga:footerNote`, up to four ordered notes of inline Markdown, after the
  profile's `dct:rights` copyright line.

A project adds notes of its own with `ga:footerNote` on its `ga:Project`,
`ga:SiteOverlay` or profile, also up to four. They follow the notes of the
footer, whichever theme the website has and whether or not that theme supplies
the footer:

```turtle
<urn:example:project> a ga:Project ; ga:theme ga:EkgfTheme ;
    ga:footerNote <urn:example:grant> .
<urn:example:grant> ga:order 1 ; dct:description "Funded by the *Harbour Fund*." .
```

`ga:socialLink` entries (`ga:url`, `ga:order`, `ga:iconName` such as
`fontawesome/brands/github`, an optional `dct:title`) come from the profile or,
failing that, the nearest theme declaring any. No declaration removes or moves
the GraphArch credit.

```turtle
<urn:example:profile> ga:siteFooter <urn:example:footer> ;
    dct:rights "Copyright 2026 Example" ;
    ga:socialLink <urn:example:github> .
<urn:example:footer> a ga:SiteFooter ;
    ga:footerGroup <urn:example:about>, <urn:example:connect> ;
    ga:footerLicense <urn:example:license> ;
    ga:footerNote <urn:example:note> .
<urn:example:about> dct:title "About" ; ga:order 1 ;
    dct:description "Example builds [harbours](https://example.org/)." .
<urn:example:connect> dct:title "Connect" ; ga:order 2 ;
    ga:socialLinks true .
<urn:example:github> ga:url "https://github.com/example" ;
    ga:iconName "fontawesome/brands/github" ; ga:order 1 .
<urn:example:license> dct:title "CC BY-SA 4.0" ;
    ga:url "https://creativecommons.org/licenses/by-sa/4.0/" .
<urn:example:note> ga:order 1 ; dct:description "A member of *Umbrella*." .
```

A documentation site without identity or header links keeps its title,
sections, search and repository link on one row.
`ga:EkgfSiteTheme`, the ekgf.org website, keeps that single row with its
identity: the brand logo and wordmark replace the title and the identity marks
follow the controls. It adds the colour scheme toggle beside the repository
link, omits the companion PDF control, titles pages
`Page | Site`, and folds its sections into a menu button in narrow windows.

## Repository families

An owner with many repositories, such as a GitHub organization, can group them
in families. Every website then has a menu beside the name in the row above its
header, that of its [umbrella](#umbrellas) or
[organization](#the-row-of-an-organization). A website without such a row has
the menu beside its title. The menu is a list of
families, and the repositories of each with their descriptions. The
repository of the website is marked, and its family is open. On a phone the
families start closed, with the family of the website marked. There is nothing to configure
in GraphArch. A build does this when the project's repository is on GitHub and
a `GITHUB_TOKEN` is set.

The families are in `.grapharch/families.ttl` of the owner's `.github`
repository:

```turtle
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix annotation: <https://ekgf.org/ontology/annotation#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

<urn:example:tools> a artgov:Family ; rdfs:label "Tools" ;
    rdfs:comment "Tools for harbours." ; annotation:sortKey "01" .
<urn:example:cranes> a artgov:Module ; rdfs:label "Cranes" ;
    artgov:inFamily <urn:example:tools> .
```

Families are in the order of their `annotation:sortKey`, which takes the place
of the label. A module is a heading within its family.

An owner can host families of another authority, such as a standards body.
`artgov:governedBy` of a family says who governs it, and `rdfs:label` names that
authority:

```turtle
<urn:example:tools> artgov:governedBy <urn:example:harbour-board> .
<urn:example:harbour-board> rdfs:label "Harbour Board" .
```

A menu with families of several authorities has a heading for each. The
authority that governs the family of the website's own repository is first,
or the one with the most families when that repository has no family. The
others follow by label. A family with several authorities is listed once: under
the website's own authority, else under the first by label. The quality report
lists an authority without a label as `authority-without-name`.

Each repository states its own family, or its module, in its
`.grapharch/grapharch.ttl`:

```turtle
<https://github.com/example/tool> a artgov:Repository ;
    artgov:inFamily <urn:example:tools> .
```

A file with only such statements configures nothing else: the repository keeps
its zero-configuration website. The statements can also stand beside a
`ga:Project` or `ga:SiteOverlay`. They apply only to the repository that they
name, so a fork or a source archive with the file builds as without it.

The rest has defaults:

| In the menu | Default | Stated in `grapharch.ttl` |
| --- | --- | --- |
| Name | title at the top of `README.md`, else the name on GitHub | `dct:title` |
| Description | description on GitHub | `dct:description` |
| Link | website on GitHub, else the repository | `ga:publicationUrl` |

The statements are about the address of the repository or about the only
`ga:Project` of the file. Forks and archived repositories are left out, and so
are families without repositories to show. A repository without a family is
not in the menu; the quality report lists it as `repositories-without-family`.

### Families of a part of an organization

A team in a large organization often cannot add a file to the organization's
`.github` repository. It can use a repository of its own as the root of its
families. Each repository names that root in its `.grapharch/grapharch.ttl`,
beside its family:

```turtle
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<https://github.com/example/tool> a artgov:Repository ;
    artgov:inFamily <urn:example:tools> ;
    ga:familiesRepository <https://github.com/example/root> .
```

`.grapharch/families.ttl` of the root describes the families as above, and lists
the member repositories on the address of the root:

```turtle
<https://github.com/example/root> a artgov:Repository ;
    artgov:inFamily <urn:example:tools> ;
    ga:memberRepository <https://github.com/example/tool> ,
        <https://github.com/example/crane> .
```

- Without `ga:familiesRepository`, the root is the `.github` repository of the
  owner. A repository whose own `families.ttl` lists members is its own root.
- A root lists at most 1000 repositories, all of its own owner. A build asks
  GitHub for these only, so it does not matter how many others the owner has.
- The menu has a listed repository only when that repository names the same root.
  A fork or an archived repository is in it too, because the root lists it. The
  root is in the menu when it has a family.
- The quality report says as `family-members-mismatch` which repositories do
  not name the root, whether the root leaves out the website's own repository,
  and how many repositories the token cannot read.
- [What a website may name](#what-a-website-may-name) applies to the root and
  its members too.

### Build the menu from a checkout

The `GITHUB_TOKEN` of GitHub Actions cannot read other private or internal
repositories. Check out the root beside the source and name its directory:

```sh
grapharch build --offline --strict --families-checkout ../root
```

The build then makes no request for the menu. The menu has the repositories that
`families.ttl` in the checkout lists. The build does not find out who may know
them: **the file decides which names the website shows**, also on a public
website. The other repositories cannot speak for themselves, so the file also
states their families and what their entries show:

```turtle
<https://github.com/example/crane> artgov:inFamily <urn:example:tools> ;
    dct:title "Crane" ; dct:description "Lifts and lowers." ;
    ga:publicationUrl <https://docs.example.org/crane/> .
```

Everything but the family is optional. What a repository states in its own
`grapharch.ttl` comes first where the build can read it. An offline build of
the root itself needs `--families-checkout .` too.

### What a website may name

The visibility of the repository that a website is built from decides which
repositories its menu names. What the token can read does not matter.

| Website built from | Repositories in the menu |
| --- | --- |
| public repository | public |
| internal repository | public, internal |
| private repository | public, internal, and the private ones that its project names |

A project names a private repository with `ga:listedRepository`:

```turtle
<urn:example:project> a ga:Project ;
    ga:listedRepository <https://github.com/example/secret-tool> .
```

A repository counts as public when GitHub does not say what it is. When the
project's `ga:repository` and the clone's `origin` are different repositories,
the more visible one decides. The names of other repositories are in no page,
knowledge graph, report or cache. This also holds for the families: they are
only shown when the repository that describes them may be named. Of a root repository
that is not public, a build keeps nothing in its cache.

With `--families-checkout` this table does not apply: whoever builds the website
decides that it may name every repository that the file in the checkout lists.

A website can be public although its repository is private, for example on
GitHub Pages. Its menu then names internal repositories. Turn that website off or
make its repository public if its readers may not know them.

### Without GitHub

A build keeps the list of repositories for ten minutes, and uses it longer when
it is offline, has no token or gets no answer. It then shows public
repositories only. Without such a list the website has no menu. The build goes
on, and reports `repository-families-unavailable` only when the project states
a family or a root repository, or when a `--families-checkout` is not usable.

GitLab and GitHub Enterprise Server have no menu yet.

## Umbrellas

Several websites can have one parent, such as a community or a product suite.
Declare that parent once as a `ga:Umbrella` and select it with `ga:umbrella` on
a shared theme, or on a profile. It has a `dct:title`, and its
`ga:brandLogo`, `ga:headerLink` and up to four `ga:identityMark` partner badges
are the parent's, as described above:

```turtle
<urn:example:theme> a ga:Theme ; ga:baseTheme ga:EkgfTheme ;
    ga:umbrella <urn:example:parent> .
<urn:example:parent> a ga:Umbrella ; dct:title "Example" ;
    ga:brandLogo <urn:example:brand> ; ga:headerLink <urn:example:about> .
```

A website's own `ga:identityMark` replaces the parent's badges, and
`ga:identityMark ()` leaves them out. A theme's does the same, unless the
umbrella is declared nearer to the website than that theme.

A website under an umbrella has a two-level header. A slim, muted strip shows the
parent's brand with the menu of repository families, its links and its badges.
Below it are the project's `dct:title`, the project
sections and the profile's `ga:headerLink` entries, then search, the colour
scheme toggle and the repository link. Both rows align with the page content.
The parent's brand, the site title, the sidebar text and the footer's first
column start on one line; the first parent link, the first section, the page
content and the footer's second column start on another. The brand logo's
`ga:edgeAnchor` decides how it meets the first line: `0`, as on the EKGF
brand, hangs its symbol outside so that the wordmark starts on the line, and
without it the logo's outer box starts there. Dragging the sidebar's edge moves
the second line everywhere at once; the saved width applies before the page is
first shown and holds across the websites on the same origin.
On narrow screens the sections and the parent strip fold into one menu.
Breadcrumbs start at the site and are omitted on the pages the sections open.
`ga:EkgfTheme` declares the EKGF umbrella this way in the
[theme catalogue](https://ekgf.org/grapharch/data/ontologies/ga/other/ontology/themes.ttl/).

With `ga:RepositoryTheme` and the themes that look like it, the strip is above
the usual header. It scrolls out of sight, and the header stays. The EKGF site
skin has no strip: selecting an umbrella with it is an error, and so is an umbrella without a title or a brand logo.

### The row of an organization

A website whose repository is in a [family](#repository-families) has a
row above its header. When neither the project nor its theme selects an
umbrella, the row is that of the organization. An organization can state its
umbrella once, in the same `.grapharch/families.ttl`, on its address on GitHub.
A [root repository](#families-of-a-part-of-an-organization) can state it on its
own address, which comes first. The umbrella can have any brand:

```turtle
<https://github.com/example> ga:umbrella <urn:example:parent> .
<urn:example:parent> a ga:Umbrella ; dct:title "Example" ;
    ga:brandLogo <urn:example:brand> .
<urn:example:brand> a ga:BrandMark ; dct:title "Example" ;
    ga:url "https://example.org/" ; ga:image "https://example.org/logo.svg" .
```

Its addresses are absolute, and an image can be a `data:` URL. If it is not
usable, the build goes on and the quality report says why, as
`organization-umbrella-unusable`.

Without such an umbrella the row has the name of the organization, linked to
the website in its GitHub profile or else to its GitHub page. The names of its
families are beside it; each opens the menu at that family. On a phone only the
name and the menu are there. An offline build has such a row only with a
[checkout of the root](#build-the-menu-from-a-checkout).

`ga:umbrella ()` on the project or profile leaves the row out, also that of a
theme. A website has no default row when it is the website of the organization
itself, or when it has a `ga:brandLogo` of its own.

Use ordinary Markdown and the same page frontmatter as a documentation site.
The content before the first level-two heading forms the hero, up to the first
card: cards before that heading form a section of their own. Level-two headings
start sections; level-three headings within a section start cards. Deeper headings,
code examples, notes, links, tables, and images keep their normal meaning.
No HTML, JSX, or project-specific renderer code is required in the source repo.

A page can select a section as a bordered overview panel using its generated
heading anchor. For example, `grapharch: {subject: urn:example:home,
panel_sections: [what-is-this-project]}` presents `## What is this project?` as a
panel. The same hint can be supplied as
`<urn:example:home> ga:panelSection "what-is-this-project"` in RDF. Only the named
sections receive this treatment; headings, links, and source content keep their
meaning. A missing heading or invalid anchor fails publication.

```markdown
---
title: Example project
permalink: /
nav_order: 1
grapharch:
  subject: urn:example:home
---
# Example project

A short introduction.

[Get started](guide.md)

## Benefits

### One shared source

Publish websites and reference documents from collected content.
```

Keep the definitions in `content/.grapharch/grapharch.ttl` and build it with
`grapharch build content`. The generated directory can
be served on GitHub Pages, Vercel, or any static web host. Internal Markdown links
and retained assets use relative routes, including when the site is served under
a project subpath.

The DPROD pilot keeps its project content in
[publication/project-site](https://github.com/EKGF/dprod/tree/develop/publication/project-site).
Its existing live specification-version service remains separate: replacing a
server-rendered deployment inventory requires an explicit source and freshness
policy, rather than hardcoding a snapshot of active branches in Markdown.

## Preserving earlier page addresses

A page can declare earlier publication-relative addresses in frontmatter:

```yaml
---
title: Getting started
permalink: /guide/
aliases:
  - /getting-started/
  - /old-guide/
---
```

GraphArch retains these hints as `ga:routeAlias` on the collected page. A native
documentor can put the same property on a selected fragment to redirect an old
page address to that fragment's heading. The original content identity and
navigation placement remain independent of these addresses.

A former address that cannot belong to this website, such as a full URL or one
that starts with `../`, is left out with a `route-alias-invalid` quality issue.
The page itself is published.

Each alias produces a small static HTML redirect with a visible continuation
link, so it works on GitHub Pages without server routing rules. Browser redirects
preserve incoming query parameters and fragment identifiers; otherwise a fragment
alias opens its selected heading. Redirect pages use `noindex` and do not become
navigation entries or sitemap pages. Unsafe paths, duplicate aliases, collisions
with published files, and fragment aliases without a selected heading fail the
publication before its output replaces the previous site.

## Documentation search

Every website layout includes the same search button and keyboard shortcut,
Control-K or Command-K. Search covers titles and retained page text, with links
and matching excerpts. It runs entirely in the browser from a generated local
`search-index.json`; no service or framework is required. Hidden pages, assets,
redirects, pages marked `noindex`, and generated publication reports are omitted.
Of a class diagram, search has the names that it shows, not the data behind the
drawing.

The index is generated from the pinned publication graph and remains usable
when the original Markdown and RDF files are unavailable. The renderer streams
one page at a time. The index of up to 4 MiB of text and 10,000 pages is that text. A larger
website has an index of its words instead, so that a browser needs little memory; the
texts of the results that it shows are in files of their own. Both find the same pages,
also by a part of a word. An index of more than 32 MiB leaves pages out, with an issue. Search
results show at most 20 pages. Failed index loading is reported in the dialog.

## Search metadata and social cards

Use a short `description` in each Markdown page's frontmatter. The collector
records it as `dct:description` in the documentation graph; HTML renders it as
the search description and Open Graph description. Page titles supply the Open
Graph title and the project title supplies the site name.

### The public address

Canonical links, the sitemap and social cards need the public address of the
website. `grapharch build` uses the first of these that gives one:

1. `--site-url`, for a build that is published elsewhere, such as a preview.
2. What the sources state: `ga:publicationUrl` on the website target, else on
   the project or a site overlay, or `site_url` of an imported MkDocs project.
3. The environment variable `GRAPHARCH_SITE_URL`. The
   [GitHub Action](github-actions.md#the-address-of-the-website) sets it.
4. The platform that runs the build and hosts the website:

   | Platform | What GraphArch reads |
   | --- | --- |
   | Netlify | `URL` |
   | Vercel | `VERCEL_PROJECT_PRODUCTION_URL` (needs the project setting that exposes system environment variables) |
   | Read the Docs | `READTHEDOCS_CANONICAL_URL` |
   | GitLab Pages | `CI_PAGES_URL`, in the job named `pages` |

5. GitHub Pages, for the repository that the Git remote `origin` names. A
   custom domain is found too. This asks GitHub, so `--offline` leaves it out.

State the address yourself in these cases:

- The website is hosted elsewhere, such as on your own server, a storage bucket
  or Cloudflare Pages, which gives a build only the address of one deployment.
- The website is a folder of a larger GitHub Pages site.
- The project publishes several websites. Give each its own
  `ga:publicationUrl`.
- One repository or job builds several websites with separate commands, such as
  `grapharch build docs/a` and `grapharch build docs/b`. One build cannot see the
  others, so each would take the address of the whole GitHub Pages site and its
  canonical links would lead to the wrong pages. Give each command its own
  `--site-url`.

State it as an absolute directory IRI:

```turtle
<urn:example:website> ga:publicationUrl <https://example.org/project/> .
```

GitHub Pages of a private repository can have an address that only GitHub knows.
Set `GITHUB_TOKEN` to a token that may read it: in GitHub Actions, one with the
permission `pages: read`.

GraphArch never guesses. When nothing gives an address, the website is complete
except for the cards, canonical links and sitemap, and the quality report has a
`site-address-unknown` issue of severity `info` with the reason. A folder that is
in no Git repository gets no such issue. `grapharch
site-url` prints the address that a build would find, or that reason. A preview
with `grapharch serve` does not look for an address.

`ga:thisVersion` and `ga:latestVersion` belong to specifications. On a website
target they are not used: the build reports `misplaced-website-address` and looks
for no other address.

The renderer combines that base with each page's route to emit canonical and
Open Graph URLs, `sitemap.xml`, and `robots.txt`. Canonicals deliberately retain
the configured public domain when the same artifact is deployed as a preview.
Builds without a
public URL leave out canonical URLs and the generated sitemap and robots file.
Invalid public URLs fail publication.

With a public URL, GraphArch also generates a 1200 × 630 PNG
for each website page and adds an absolute `og:image` URL to its HTML.
The image shows the project and page titles. Inline tab views share their
canonical page's card. Publish the complete website output, including
`social-cards/`, to GitHub Pages or another static host. Use the public HTTPS
address, including the repository path for a GitHub Pages project site, so
messaging clients can fetch both the page and its image.

The sitemap lists indexable HTML pages, including pages hidden from navigation
with `nav_exclude: true`. To keep a page reachable by direct link while leaving
it out of search, set `noindex: true` in its Markdown frontmatter or
`ga:noindex true` on its RDF page. This emits `noindex,follow` and omits the page
from the sitemap and the built-in search index. Redirects, generated reports,
and the error page also carry a noindex directive. Assets are omitted from the
sitemap.

To leave a source out of the published site entirely, use `.grapharchignore`
with Git ignore syntax, the existing repository ignore files, or project
exclusions such as `ga:excludeSourcePath` and `ga:excludeSourcePattern`.
Do not publish private files. Pages using `noindex` must stay crawlable for
search engines to see that directive.

GraphArch preserves an authored `robots.txt`. When hosted at the origin root,
the generated default permits crawling and advertises the sitemap. For a site
mounted below the origin (for example `/project/`), advertise the sitemap in
the origin's root `robots.txt` or submit it directly in Google Search Console.
Crawlers read robots rules at the origin root.

## Feature cards

Keep card prose in Markdown and select its presentation in the same frontmatter:

```yaml
grapharch:
  feature_sections: [benefits]
  card_icons:
    one-shared-source: {name: network, tone: primary}
```

`feature_sections` selects level-two headings for centered section titles and
restrained feature cards. `card_icons` maps level-three heading anchors to
optional decorative icons. Available names are `network`, `file-json`,
`git-branch`, and `shield`; tones are `primary` and `accent`. Unknown names,
tones, or heading anchors fail publication. The source prose is unchanged and
can be reused in a PDF without importing website decorations.

Equivalent RDF uses `ga:featureSection "benefits"` and `ga:cardPresentation`
with `ga:headingAnchor`, `ga:iconName`, and `ga:iconTone`. The collected hints
remain in the KG, so rendering does not reopen the Markdown file. Lucide icon
license notices are retained with the generated website's identity credits.

### Resource lists

Select `grapharch.resource_sections: [articles-talks]` to present a level-two section as a single-column list of resources. Its level-three headings remain canonical content headings. Cards use smaller horizontal icons; link-only paragraphs become calls to action with decorative external-link symbols. Select `book-open` in `card_icons` with explicit `primary` or `accent` tones. A section cannot select both feature and resource presentation. These hints are retained in the publication graph and do not duplicate the Markdown prose.

### Page introductions and shared styling

Project pages use a left-aligned introduction by default. A campaign landing page opts into `grapharch.hero: landing`; `introduction` is the other supported value. These are semantic roles, with widths and typography supplied by the shared theme. All ordinary card grids share the same title, muted prose, padding, border and elevation system as feature cards. Resource lists retain their horizontal composition. Plain prose uses a narrower reading measure than card grids.

`card_icons` can also identify a level-two section heading, for example an adoption step or a concept panel. Supported icons include the original network, file-json, git-branch, shield and book-open icons, plus triangle-alert, search, plug, users, megaphone, layers, store, cloud, rocket, folder-open, quote, package, database, file-box, sparkles, vote, circle-check, archive, clock, circle, github, arrow-right, history, clock-plus, trending-up, lightbulb, building-2, target, handshake, file-text, download, briefcase, graduation-cap, mail, map-pin and external-link. Tones are `primary`, `accent` or `muted`. Decorative icons are bundled with their license and remain explicit source metadata.

A card presentation may add `badge: Frozen` to show a short status badge beside the card title in the icon's tone. Naming the page title's anchor in `resource_sections` presents the cards directly after the introduction as a resource list. In a resource list, a card whose title is one link gets a trailing arrow and acts as that link, and a paragraph that is wholly emphasized becomes the card's small metadata line.

Select `grapharch.timeline_sections: [timeline]` to present a section's ordered list as a vertical timeline. Each item opens with a `Status — when` paragraph; a following paragraph that is wholly strong text is the item's title. Declare every status with its icon and tone:

```yaml
timeline_statuses:
  Done: {name: circle-check, tone: primary}
  In progress: {name: clock, tone: accent}
  Planned: {name: circle, tone: muted}
```

An undeclared status fails the build.

### Marketing pages

`grapharch.frame: marketing` presents a page full width, as a marketing site
does: without the sidebar, outline, breadcrumb trail, page dates or
previous/next links (`ga:pageFrame ga:MarketingFrame`, plus a
`ga:hiddenRegion` per omitted region). Its sections are styled by heading
anchor with `section_styles`:

```yaml
grapharch:
  frame: marketing
  section_styles:
    about-ekgf: {columns: 2, lists: plain, intro: narrow}
    what-we-do: {arrangement: prose}
    resources: {columns: 3, card_links: marked}
    get-in-touch: {arrangement: lead, card_actions: links, intro: centered}
    send-us-a-message: {card_actions: buttons}
    looking-for-documentation: {surface: accent}
    get-involved: {surface: muted}
    the-diagram: {heading: hidden, text: caption}
    why-quadrants: {width: half, lists: terms}
    at-the-center: {width: half}
    how-to-use-it: {columns: 2, heading: centered, surface: rule, cards: plain}
```

The page title's anchor styles the cards directly after the introduction;
a level-two anchor styles its section; a level-three anchor styles that one
card, which takes its surface and card action style. `columns` (1–4) sets the
card columns on wide screens; `lists` is `plain`, `disc` or `terms` (each
item's leading strong term stands in a column beside its text); `arrangement` is
`grid`, `lead` (the first card spans two columns beside the others, which
share an aside) or `prose` (level-three headings stay headings);
`card_actions` shows link-only card paragraphs as `buttons` (the first solid),
full-width `block` buttons or `links`; `surface` is a `muted` panel, an
`accent` gradient callout or a `rule` above a spaced section; `intro` makes
the page introduction `narrow` or `centered`; `card_links: marked` ends a
linked card with its link's icon. `heading` is `hidden` (kept for assistive
technology, as for a section that is only a figure) or `centered`;
`text: caption` sets the section's prose as a small centred caption;
`width: half` lets adjacent half sections share a row on wide screens; and
`cards: plain` drops the card frames, setting titles in the accent colour.
Every value is validated; an unsupported one fails the build. `card_icons`
also accepts level-four headings inside a card, which then lead with the
icon, for contact rows. The bundled icons include building-2, target,
handshake, file-text, download, briefcase, graduation-cap, mail, map-pin and
external-link.

### External redirects

A route whose content now lives on another website is declared on the
profile, and GraphArch writes a redirect page there instead of a stub:

```turtle
<urn:example:profile> ga:externalRedirect <urn:example:redirect:method> .
<urn:example:redirect:method> ga:redirectRoute "method" ;
    ga:url "https://ekgf.org/method/" .
```

The URL must be absolute HTTP(S); a route that is a published page or asset
fails the build.

Three more section presentations are selected by heading anchor. `callout_sections: [join-us]` presents a section as a call-to-action band on the accent colour, keeping its heading, prose, list and links-only action row; the first actions are solid and a final one of several is outlined. `term_sections: [standards]` presents a section's level-three cards as a term/definition list: each heading is a term in its card presentation's tone, a following wholly strong paragraph is its expansion, and the rest of the card is the definition beside it; a term heading that is one link makes the row that link. `testimonial_sections: [testimonials]` presents a section's level-three cards as testimonials: each card opens with a quotation mark (the bundled `quote` icon, or the icon its `card_icons` entry names), then its block quotation, a rule, the person's heading and the attribution paragraph. `closing_sections: [what-is-it]` presents a section as the page's closing statement, its heading and prose centred in a reading measure on a tinted band; themes that do not style it keep it as an ordinary section. `compact_sections: [step-1, step-2]` gives sections a smaller heading and a tighter rhythm, so consecutive compact sections read as one section of steps. A section takes one of the callout, term, testimonial, closing, feature, resource or timeline presentations; compact combines with any of them. Links in a section's action row are marked as leading to another page or away from the site, as in cards.

A publication inventory may declare its website root with `dcat:landingPage`. Versions beneath it then show their path relative to that root, such as `/spec/main`, while their links stay relative and correct.

Every website footer, on every theme, ends with a line naming the generating GraphArch build and linking the provenance page; no theme or profile removes it. The header's source icon links to the project's `ga:repository`; a profile may instead name an account with `ga:headerSourceLink`, such as `<https://github.com/EKGF>`, an HTTPS URL. A thematic break (`---`) ends the current card, so a following block quote is shown as the section's closing note. A footer link may name a bundled icon with `ga:iconName`, such as `github`.

Links to absolute URLs beneath the website's `ga:publicationUrl`, or beneath the address given with the build, render relative to the linking page; those locations are used only for canonical, Open Graph and sitemap URLs. When a website registered with `ga:siteRegistry` has a longer address that matches, the link leads to that website and stays absolute.

### Links to the website's own address

A build checks links that spell out the website's own address, without using the network. A link that leads to no page, file, redirect or heading of the build is an `own-address-not-found` warning. The link stays as it is, and links into one missing folder are reported together.

Links to the website in its header, footer and navigation are checked too, also when they are stated without the address, such as `reference/`. Each is reported once, not once for every page that shows it.

These are not reported, because something else publishes them:

- other targets of the project, and the versions that a target or a [publication inventory](publication-versions.md) names;
- folders named after a version, a branch or a preview, such as `v1.2/`, `latest/`, `main/` or `pr-12/`;
- websites in `ga:siteRegistry`;
- folders that the project names with `ga:publishedSeparately`.

The specifications of a website, and their [further addresses](chapters.md#further-addresses), are written after its pages, so links to them are checked last. A page or heading that a specification doesn't have is the same warning. The build prints it with the issues of the specifications, but `quality-issues.html` doesn't list it, because that page is already written. For the same reason, `--fail-fast` then stops a build whose website is already replaced.

Use `ga:publishedSeparately` for a folder that a later step adds to the published website:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:example:project> a ga:Project ;
    ga:publicationUrl <https://example.org/harbour/> ;
    ga:publishedSeparately "gallery/" .
```

The value is a path relative to the address of the website. It counts only in [the project's own definitions](site-overlays.md#where-hints-count).

## Separate chapters

Set `ga:layout "sectioned"` on a website profile and provide a primary
`ga:Navigation` tree. Its root entries become the secondary navigator tabs.
Each entry selects an existing page with `ga:page`; nested `ga:parentEntry`
entries assign additional page roots to that section. Descendants inherit their
section through the ordinary page hierarchy, so direct links select the same tab
and sidebar as navigation from the home page. Pages must belong to exactly one
section: missing or conflicting ownership fails publication.

The renderer derives each section's sidebar from its selected pages. Do not also
configure an independent sidebar tree. A section with one page has no sidebar;
for example, a gallery landing page can stand on its own while its generated
showcase introductions retain the gallery's active tab. All routes remain the
existing page routes. Section names and destinations are publication data, not
renderer-specific product names. The ordinary `documentation` layout continues
to support independently authored primary, sidebar and footer trees.

Because each primary tab owns a set of this website's pages, a sectioned
website cannot also take an independent sidebar, and its tabs cannot lead to
another website. A family of sites whose shared primary navigation links to
sibling websites uses `ga:layout "documentation"` instead, with explicit
primary and sidebar trees; see [self-hosted documentation](self-hosting.md).
