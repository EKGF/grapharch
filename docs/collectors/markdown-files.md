---
title: Markdown File
parent: Collectors
nav_order: 4
permalink: /collectors/markdown-files/
grapharch:
  subject: urn:grapharch:docs:collectors:markdown-files
---

# Markdown File Collector

Write pages, guides, explanations, and examples in Markdown. GraphArch collects
the text, publication hints, and referenced assets into its documentation graph.
Website, specification, and PDF renderers then use that retained content, even
after the source files have been removed.

This collector documents [authored pages and guides](../documentable-things/authored-documentation.md).
Writing about an ontology does not declare its classes or properties; use the
[RDF File Collector](rdf-files.md) for the ontology itself.

## Start with a page

````markdown
---
title: Product guide
nav_order: 2
permalink: /guides/products/
grapharch:
  subject: urn:example:product-guide
---
# Product guide

Explain how publishers describe their products.

- [x] Publish an identifier
- [ ] Review the description

> [!NOTE]
> Keep identifiers stable between publications.

```json example
{"title": "UK Bonds", "type": "DataProduct"}
```
````

Place the file beneath your documentation content root. The
[website build guide](../usage/self-hosting.md) explains discovery, project
configuration, and publication. Frontmatter is optional; website builds use an
explicit title when supplied, otherwise the first heading, then the filename.
Invalid frontmatter fails collection rather than being replaced with defaults.

## Supported Markdown

GraphArch supports GitHub Flavoured Markdown alongside ordinary Markdown:

| Content | Publication behavior |
| --- | --- |
| Headings, paragraphs, emphasis, links, lists, and quotations | Retained as authored content, with links resolved for the selected publication. |
| Tables and strikethrough | Rendered in HTML and PDF. |
| Task lists | Checked and unchecked states remain distinct. |
| GitHub alerts | `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, and `[!CAUTION]` become labelled callouts. |
| Fenced code | Language-labelled code receives static syntax highlighting where supported; code is never executed. |
| Footnotes | References link to a closing footnote list; repeated references reuse the same note. |
| Marks, keys, emoji, bare links, definition lists and more | Shown as described in [Markdown notations](../usage/markdown-notations.md). |

Add `example` after a fence's language, as in `json example` above, to request a
numbered example in specifications, companion websites, and PDFs. Keep a blank,
unquoted line between separate alert blocks. Markdown syntax inside code
examples remains literal.

### Tabs, callouts, figures, and included text

The collector also recognizes the supported Material-style tabs and admonitions,
collapsible content, figure captions, explicit anchors, and source-fragment
includes described in [content groups and callouts](../usage/content-groups.md).
Those constructs become retained documentation content; they do not require
MkDocs or its plugins during publication.

That guide contains the authoring syntax, include-root configuration, dependency
provenance, and limits. Local includes remain inside explicitly selected roots;
Git blob collection does not use the local-file include resolver.

## Images and diagrams

### Keep illustrations with the page

```markdown
![Product lifecycle](../assets/lifecycle.svg)
```

The Markdown collector describes image references; publication builds schedule
specialized image collectors to retain their bytes. Website image paths resolve
from the page's directory and must remain inside the documentation content
root. A standalone local Markdown file uses its
parent directory as that root. Pinned repository Markdown resolves images inside
the selected Git revision. Supported HTTPS references are collected before
publication; rendering does not contact their hosts.

PNG, JPEG, and validated SVG images retain their original bytes and source
provenance. Supply meaningful alternative text. See the
[Image Collector](images.md) for file and decoding budgets, safe SVG rules,
interactive SVG navigation, and light/dark image variants. In a local source
tree, a missing image, unsafe SVG content or a path escaping the selected root
leaves the image's alternative text on the page and is reported as a
[quality issue](../usage/build-policy.md).

### Draw a flowchart in Markdown

```mermaid
flowchart LR
    Sources[Authored and structured sources] --> KG[(Documentation graph)]
    KG --> Website[Website]
    KG --> Document[PDF document]
```

Fenced Mermaid **flowcharts and state diagrams** become retained static SVG during
the document stage. Flowcharts support labelled nodes, subgraphs, and edges.
State diagrams support labelled states, initial and final markers, and labelled
transitions, including self-transitions.
A diagram that GraphArch cannot draw never ends the build: the page shows its
source, and an `unsupported-mermaid-diagram` warning names the file, the line
and the reason. That applies to the other Mermaid diagram types, to source with
a mistake, to interactive links and initialization directives, and to a diagram
of more than 128 nodes or 256 edges. It also applies to a flowchart statement
that GraphArch cannot read completely, such as a label with an unclosed
quotation mark, or an arrow with a label followed by another arrow in the same
statement: write those arrows as separate statements. The same goes for a
subgraph without members. When an arrow of a drawn diagram crosses a
box that it does not connect, a `mermaid-arrow-crosses-box` observation says so. A strict build policy can reject them. HTML and PDF reuse the retained diagram without a browser-side
diagram service.

For separately authored `.puml` files, use the
[PlantUML Collector](plantuml.md). Its configuration connects the generated SVG
to a normal Markdown image reference; its local renderer and include rules are
separate from fenced Mermaid support.

## Page identity and navigation

| Frontmatter | Purpose |
| --- | --- |
| `title` | Supplies the page title. |
| `grapharch.subject` | Identifies the documented subject with a stable IRI. |
| `parent` and `nav_order` | Place the page in website navigation. |
| `permalink` | Gives the page an explicit website route. |
| `grapharch.fragment` and `grapharch.fragments` | Identify reusable whole-page or selected-section content. |

Several pages can state the same `subject` or fragment identifier. All of them
are published, each with its own title and address. The identifier belongs to one
of them, and links to it lead there: the page that would keep an address when
[two files have the same one](#two-files-with-one-address). A
`page-identifier-shared` warning names both files and lines.

A key that is there twice, such as a second `title`, does not cost the page:
the first one counts, and a `frontmatter-key-repeated` warning names the line of
the other.

### A page about something that an RDF file describes

`grapharch.subject` can be the IRI of something that an RDF file describes too,
such as an ontology. Both can have a title and a description, and both keep
them:

- The page shows what its own file states: its heading, browser title, place in
  the navigation, breadcrumbs, search results and description. What the page
  does not state comes from the RDF file.
- Where the ontology itself is named, it has the title of the RDF file.

`ga:navigationOrder`, `ga:navigationHidden`, `ga:noindex` and `ga:parentTitle`
in the RDF file place a page whose own front matter says nothing about them. Of
texts in several languages, the website shows the one in English, and then the
one without a language.

An RDF file, or two of them, can also state two titles of one resource in the
same language. That is no reason to end a build. Wherever the website shows one,
it is the same one: the first in alphabetical order. A `text-stated-twice`
warning names the file and line of each. Two titles of a resource in the
project's own configuration, such as a `ga:Target`, do end the build. An ontology
can have several descriptions: its introduction shows them all.

`parent` is the title of another page. When no page has exactly that title,
GraphArch uses the one page whose title differs only in upper and lower case.
If there is none, if several pages have the title, or if the parent is beneath
the page itself, the page stays where its folder places it. Each of these is
reported as `page-parent-unmatched`, and the page is published.

Without an explicit `nav_order`, the website home page appears first; other
pages sort alphabetically by title. Explicit navigation orders and configured
navigation trees remain authoritative.

Logical identity and navigation are independent of the physical filename.
See [content and documentation hints](../features/content-and-hints.md) for the
relationship between subjects, fragments, scopes, profiles, and publication
placement. The next section shows how to select shared Markdown sections.

## Where the pages come from

A website build discovers pages and their publication hints. Repository
collection reads the selected revision, retaining its source provenance.

For repository selection and caching, see the
[Repository Publication Collector](repository-publications.md). All modes retain
content in the KG; renderers do not reopen Markdown files to reconstruct it.

## Websites of examples

A repository can contain the source of other websites, such as that of an
example. A page there with `permalink: /` is the home page of that website, and
not of yours. When GraphArch builds the whole repository, it publishes the pages
of such a project at the addresses of their files:
`examples/pier/content/index.md` is at `/examples/pier/content/`. Their
`permalink`, former addresses and `grapharch: site:` count only when you build
the project itself.

These folders are projects of their own if one of their pages has
`permalink: /`:

- a folder in one named `examples` or `example`
- another Git repository, such as a submodule
- a folder with a `.grapharch` folder

## Two files with one address

Files such as `quay.md` and `quay/index.md`, or two pages with the same
`permalink`, have the same website address. One of them is published. A
`page-address-claimed` issue names both files, and `--strict` fails. The address
goes to the first of these:

1. a page that states it, with a `permalink` for example
2. a Markdown page, before an MDX page
3. another page, before a `README`
4. the first in path order

Addresses that differ only in upper and lower case count as the same, because
some file systems cannot hold both.

A page that you write goes before one that GraphArch makes. With a `code.md`, the
overview of the Code chapter is published at `/code-2/`, or at the next free
number. The menu and the links to it follow, and a `page-address-claimed` issue
names both pages. With a `repository.md`, the whole Repository chapter moves to
`/repository-2/`. The website's PDF gets another name if a page has its address.

The website writes some files that cannot move, such as `style.css`,
`search.js` and `grapharch.js`. A page with such an address, from a file `style.css.md` for example,
is not published. A `page-address-claimed` issue names it, and `--strict` fails.

A tab of a page has an address beneath that of the page, such as `/setup/linux/`.
If another page or the Repository chapter has it, the tabs of the first page have
no addresses of their own and are shown on that page only.

A link to the other file leads to the published page only when both have the same
title and text. Otherwise it is a link to a file that is not a page. An alias that
is the address of another page does not redirect, and a `route-alias-invalid`
issue reports it.

## MDX pages

A page may have the extension `.mdx` wherever it may have `.md`. GraphArch reads
its Markdown and never runs its JavaScript:

| In the source | On the page |
| --- | --- |
| `import`, `export`, `{/* comment */}` | nothing |
| `{"text"}`, `{12}` | the text or number |
| any other `{expression}` | the expression as code, with an `mdx-shown-as-written` issue |
| `Note`, `Tip`, `Info`, `Warning`, `Caution`, `Danger` | a callout |
| `details` with a `summary` | a callout that opens and closes |
| any other component with content | its content, after the text its attributes give readers |
| any other component without content | the text its attributes give readers |

The attributes for readers are `title`, `name`, `label`, `summary`, `description`,
`caption` and `alt`. An `href` or `to` becomes a link and a `src` an image. A
component within a sentence that has none of these shows its `id` or `number`, so
that the sentence still names what it refers to.

If one other component with content has that `id`, anywhere on the website, the
reference leads to it, and the `id` is also shown before its title. A link can name
the component with its `id`, or as it would name the heading `id — title`. References
to an `id` that no component with content has, or that several have, are plain
text; one `mdx-reference-unresolved` issue counts them.

One `mdx-component-unknown` issue for each other component gives the number of
its uses and pages, and the attributes that are not shown. A tag without its
partner is shown as text, and costs the page nothing else. Code, whether in a
fence or within a line, is never read as MDX.

MDX tools write the address of a heading in different ways. When an MDX page has
no heading with exactly the address in a link, the link leads to the only heading
with the same letters and digits.

If `quay.md` and `quay.mdx` are both there, the Markdown page is published: see
[Two files with one address](#two-files-with-one-address).

The content of an imported `.mdx` page is not shown where it is imported.

## Validation and boundaries

- MDX components and embedded JavaScript are never executed. See
  [MDX pages](#mdx-pages) for what is shown instead.
- Arbitrary raw HTML is rejected. Only explicitly supported authoring forms,
  such as those documented for figures, anchors, and SVG images, are converted
  into semantic content.
- Markdown input is bounded to 1 MiB. Content groups, includes, images, and
  reusable sections have their own documented budgets.
- Invalid hints, malformed supported constructs, missing references, and
  unsupported diagram syntax fail explicitly.

## Reuse canonical content in several publications

Give shared content an explicit fragment IRI. Optional section hints map heading
anchors to stable fragment IRIs; the heading anchor is the lowercase title with
spaces replaced by hyphens, with numeric suffixes for repeated headings.

```markdown
---
title: Product guide
grapharch:
  subject: urn:example:product-guide
  fragment: urn:example:content:product-guide
  fragments:
    product-identity: urn:example:content:product-identity
---
# Product guide

## Product identity

Write this explanation once. Both the website and the overview use this text.

## Implementation detail

Keep more detailed instructions available to the website's readers.
```

The whole-body fragment includes all authored Markdown after the frontmatter.
Each section fragment retains its heading and prose through the next heading,
including lists and code blocks. It records `ga:derivedFrom` the whole fragment;
its topic retains hierarchy and source-contribution metadata. A standalone or
pinned Git collector emits these same identified sections when hints are present.
If a configured Git collector also specifies `ga:fragment`, it must agree with
the whole-body hint.

Select the shared section through the existing scope, profile, and placement
model. The profile chooses content and presentation; it does not rewrite prose.

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .

<urn:example:overview-scope> a ga:Scope ;
    ga:include <urn:example:product-guide> ;
    ga:traverse ga:topic ; ga:maxDepth 1 .
<urn:example:overview-profile> a ga:Profile ; ga:theme ga:OverviewTheme ;
    ga:placement <urn:example:overview-placement> .
<urn:example:overview-placement> a ga:Placement ; ga:order 1 ;
    ga:component <urn:example:identity-component> .
<urn:example:identity-component> a ga:Component ;
    dct:title "Product identity" ;
    ga:fragment <urn:example:content:product-identity> .
```

A website has every page once, with all its sections. When your own placement
has a fragment of one of its pages, the whole page gets that place among the
pages.

A component with several whole-body fragments needs a different `ga:order` on
each fragment. The order of a section is its place on its page, so give sections
of several pages a component and a placement each. When the order is open, the
build ends and names the file, the fragments and their orders.

The website can retain the whole guide while the PDF selects only product
identity. Editing the canonical paragraph updates both publications. Renderers
consume the retained fragments in the pinned KG, including after export and
restoration; they do not reread or copy the Markdown source during rendering.
Missing section anchors, invalid IRIs, duplicate section IRIs, and conflicting
whole-fragment hints fail explicitly. Each file supports at most 1,024 section
hints, matching the existing section budget.
