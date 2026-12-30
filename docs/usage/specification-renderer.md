---
title: Specification renderer
layout: default
parent: Usage
nav_order: 3
grapharch:
  subject: urn:grapharch:docs:topic:usage:specification-renderer
permalink: /usage/specification-renderer/
---

# Specification renderer

Use `ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>` to publish a standards-style HTML document.
This is a dedicated renderer within the Grapharch CLI, distinct from the generic
HTML renderer's `ga:theme ga:SpecificationTheme` styling hint. It reads the same pinned
plans and validated graph revisions; there is no ReSpec or browser-side assembly.

The structure is informed by [OWL 2](https://www.w3.org/TR/owl2-overview/),
[Turtle](https://www.w3.org/TR/turtle/),
[DCAT 3](https://www.w3.org/TR/vocab-dcat-3/), and
[SHACL 1.2 Core](https://www.w3.org/TR/shacl12-core/): publication front matter,
abstract, document status, numbered sections, and a navigable table of contents.
Grapharch supplies its own CSS. The document's authority, status, copyright, and
license are graph assertions. W3C branding can be retained explicitly, or replaced
with EKGF or another authority, using the same renderer.

## Search metadata for a public HTML specification

Set `ga:publicationUrl` on a single-page or paginated HTML specification target
to the absolute HTTP(S) directory where the rendered HTML is published. Give
the target a short `dct:description` to supply search and social descriptions.

```turtle
<urn:example:target>
    ga:publicationUrl <https://example.org/specification/1.0/> ;
    dct:description "The publication requirements for Example 1.0." .
```

GraphArch generates canonical and Open Graph URLs, PNG social cards, and a
`sitemap.xml` for that edition. Directory routes are canonical even when a reader
opens `index.html`. The edition's `ga:thisVersion` continues to identify the
version in its publication header. Use `ga:publicationUrl` for the deployed HTML
address when the version IRI identifies an ontology or a file elsewhere.

When a GraphArch website contains the rendered specification at that public URL,
its sitemap also lists the edition landing page and its default robots file
advertises the edition sitemap. On an existing domain's subpath, submit the
sitemaps in Search Console or advertise them from the domain-root robots file.

## Runnable showcase

```bash
cargo run --example publish_showcase -- --specification
cargo nextest run --test website -E 'test(showcases::specification)'
cargo test --example publish_showcase
```

The output is `output/pdf/grapharch-specification/specification/index.html`, with
local `style.css` and an ownership manifest. The output root also contains the
exported KG. See `examples/specification/project.ttl` and the
[showcase catalog](examples.md).

## Document reused vocabulary

An ontology specification can include selected classes and properties from the
vocabularies it uses. For a website project with an existing `ga:ontologySource`
target, add an explicit source collector and select the reused terms in that
target's scope. For example, these additions include Dublin Core's title and
description properties:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <urn:example:> .

ex:project ga:collector ex:dublin-core-source .
ex:dublin-core-source a ga:CollectorUse ;
    ga:collectorType ga:RdfUrlCollector ;
    ga:source "https://www.dublincore.org/specifications/dublin-core/dcmi-terms/dublin_core_terms.rdf" ;
    ga:format "application/rdf+xml" .
ex:ontology-spec ga:ontologySource "vocabulary.ttl" ;
    ga:scope ex:ontology-scope .
ex:ontology-scope a ga:Scope ;
    ga:include dct:title, dct:description .
```

This extends the project's existing definitions; its target still needs the
publication metadata below. Build the site as usual, with
[`grapharch build`](self-hosting.md#build-the-site).

The specification documents the selected terms in **Reused vocabulary**, with
their original IRIs, native definitions, and definition-source links. References
from the local vocabulary link to those entries. The same content appears in the
PDF and can be rendered from the exported KG.

The [RDF URL Collector](../collectors/rdf-urls.md) handles this example's source.
Use [configured repository sources](../collectors/repositories.md#collect-one-rdf-file-from-git)
for a Git branch, tag, or commit, or an explicit local RDF-file collector.
An `owl:imports` declaration states an ontology dependency; `ga:include` selects
terms to document. See the
[GraphArch ontology](../other/ontology/README.md#reused-vocabularies-in-the-specification)
for a complete example using Artifact Governance, OMG Commons, Dublin Core,
and PROV-O.

## Publication metadata

A specification target requires these graph assertions:

| Predicate | Value |
| --- | --- |
| `dcterms:title` | Nonempty document title |
| `ga:publisher` | Authority role IRI, typed `artgov:Authority`, with an English `rdfs:label` |
| `ga:publicationStatus` | Nonempty publisher-defined status, such as `Editor's Draft` |
| `ga:publicationDate` | Valid calendar date in `YYYY-MM-DD` form, typed `xsd:date` |
| `ga:thisVersion` | Absolute HTTP(S) IRI identifying this document version; an [exact-revision build](publication-pipeline.md#exact-revision-builds) derives it from the address of the publication and the target's destination instead |
| `ga:latestVersion` | Absolute HTTP(S) IRI identifying the latest publication |

Optional target predicates are `ga:previousVersion`, `ga:editorDraft`, `ga:editor`,
`ga:author`, `ga:formerEditor`, `ga:license`, `ga:copyright`, and repeated
`ga:keyword` strings for the PDF keyword metadata. Editors are IRIs with `dcterms:title`, optional
`ga:affiliation`, and optional `ga:url` literals. A publisher may also have a
`ga:url` literal. Metadata links require absolute HTTP(S) URLs without credentials.
People are sorted by family name, then full name and IRI, unless explicit
`ga:order` values are supplied. Supply `schema:familyName` (Schema.org HTTP or
HTTPS namespace) or `foaf:familyName` for compound surnames and names whose order
cannot be inferred from the display label. Without that metadata, Grapharch uses
the last word before any comma-separated role suffix. Sorting is case-insensitive;
a person's displayed name and role are unchanged. HTML and PDF use the same order.
If any person in a role has an order, every person in that role must have a distinct
nonnegative `xsd:integer` order. Published W3C collection records source order.
At most 64 people per role are accepted. Text fields and URLs have a 4096-byte runtime limit.

Ordered `ga:MetadataRow` resources can replace the default header rows. A row with
`ga:field "custom"` supplies its value as declarative HTML in `ga:body`. Links in
such authored HTML, and in authored HTML fragments, may be relative. They stay
relative to the published page. A sibling target's PDF linked as
`../pdf/ekgf/document.pdf` is therefore reached in production, in a preview, in
the showcase gallery, and in a local build. `ga:thisVersion` identifies the
publication; it is never the base of these links. Links starting with `/` are
rejected, because their target depends on where a host mounts the output. HTML
collected from a published document is different: its collector resolves that
document's relative links against its source URL. Header rows linking to a PDF
also get a PDF download control, and the header's links are retained in the PDF.

Publication metadata is validated before publishing. An invalid publication
does not replace the last successful generation.

## Reusable authorities

An authority node denotes a governance role, typed `artgov:Authority`. It requires an English `rdfs:label` and an abbreviation
using `artgov:authorityAcronym` or the equivalent `ga:shortName`. Its player is a
distinct party linked through Commons `isPlayedBy`, when known. Reuse the UUIDs
in the EKGF authority registry; hosts and URLs do not determine identity.
Optional presentation fields are `ga:url`, `ga:accentColor`, and `ga:logo`. The accent must be a
six-digit `#RRGGBB` value. The logo is an embedded `data:image/png;base64,...`
literal, validated as PNG with limits of 256 KiB, 2048px per dimension, and 32 MiB
decoder allocation. Rendering does not fetch logos or reopen source assets.
An absent logo produces no image; it does not substitute another authority's mark.

The authority name/abbreviation appears in the publication status and vertical
banner. Its accent applies to headings and the banner. The optional logo appears
at the top right. The reading column is left aligned and limited to 50rem; the
fixed ToC uses separate number/label columns and a 27rem panel. Narrow screens
use the normal document order and an inline ToC. Wide native grammar tables use
a keyboard-accessible scroll region, preserving production names and separators.

The EKGF showcase embeds a PNG capture of the existing EKGF symbol from the
sibling website repository. It is a fixture asset, not an invented logo. Changing
only graph authority metadata is tested with another publisher name and accent.

## Published W3C document collection

```bash
cargo run --example publish_showcase -- --w3c
```

This specialized collector accepts a local snapshot of supported published W3C
HTML, not unprocessed ReSpec authoring scripts. It emits publication definitions,
metadata, independently identified fragments, sections, defined terms, examples,
and bibliography entries. Original public anchors are retained. Examples without
native IDs receive content-derived IDs. Source DOM markup is retained separately
for provenance and fidelity comparisons.

The source URL is required for this collector. Input is limited to 2 MiB. Unsupported native elements, executable event
attributes, and unresolved local references fail. Inert RDF script examples
inside `pre` are emitted as escaped source text. Native `text/html` fragments
currently work only in the specification renderer; Markdown's raw-HTML restriction
remains unchanged. A target permits at most 20,000 native/generated anchors and
50,000 native links, within the shared body/entry budgets.

The pinned N-Triples fixture is tested after export/restore and source deletion.
[ReSpec compatibility](../other/architecture/respec-compatibility.md) records
remaining authoring-source migration and exact-output acceptance requirements.

## Normative keywords

A target whose prose uses BCP 14 conformance language declares it:

```turtle
<urn:example:specification> ga:conformanceLanguage ga:Bcp14 .
```

The value is an IRI from the
[conformance language catalogue](https://ekgf.org/grapharch/data/datasets/other/ontology/conformance-languages.ttl/);
SHACL and the renderer reject any other value. With the declaration, authored
Markdown presents the standalone uppercase keywords of
[RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) as
`<em class="rfc2119">`: MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD,
SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL. Following
[RFC 8174](https://www.rfc-editor.org/rfc/rfc8174), lowercase and mixed-case
words remain ordinary prose. A multi-word form, also across a line break, is
preferred to its first word. Code spans, code blocks, headings, image text, link
destinations and raw markup are left unchanged.

Native W3C fragments already carry `<em class="rfc2119">`, and the W3C collector
declares `ga:Bcp14` when the conformance section refers to BCP 14. Their markup
is kept as published and is not wrapped again. The theme token
`ga:normativeKeywordStyle` styles both in HTML and in the PDF: the specification
theme uses W3C-style small capitals, and the reader theme and its refinements use
bold italic. Without a declaration, keywords and native emphasis render as before.

## Sections and navigation

A W3C-style profile (the default; see [W3C front matter](#w3c-front-matter))
must begin with exactly one placement having
`ga:sectionKind "abstract"`, followed by exactly one with `"status"`. Their titles
and bodies are authored content. These placements remain unnumbered. Subsequent
`"section"` placements receive numeric section numbers; `"appendix"` placements
receive lettered numbers. Glossary and reference placements remain unnumbered.
Main numbered sections cannot follow appendices.

Markdown headings are numbered relative to their enclosing component, using the
fragment's shallowest heading level as its baseline. Numbering continues across
fragments in the same component. The ToC uses the same numbering and includes
nested headings, while excluding abstract/status front matter. Stable anchors and section permalinks work without JavaScript.
Skipped heading levels and depths beyond HTML h6 fail explicitly. Shared body,
fragment, and entry budgets also apply to both streaming passes used to write
the ToC and document body.

The heading of an ontology term in a specification is its prefixed name, such as
`ekg-artgov:Authority`. The prefix is the one that the ontology prefers, or else
the one that its source files declare. A prefix that these files declare for
several namespaces is not used. Without a prefix, the heading is the term's
label, and without a label its IRI. The entry of the term always shows its whole
IRI.

The heading of an ontology term has a readable anchor: the prefix of its
namespace and its local name, joined by a hyphen, such as
`#ekg-artgov-Authority`. Bytes other than letters, digits, `_` and `-` are
written as `.` and two hex digits. The anchor is the same in every language.
A term that the document describes more than once has it at the first place.
When two terms would have the same anchor, or the document already uses it,
each of these terms gets `-` and the first 16 hex digits of the SHA-256 of its
IRI after it. A term in a namespace without a prefix keeps the anchor that
GraphArch derives from its place in the document. That anchor works for every
term.

The names of properties in the table of a term, and the names in its class
diagram, link to a page about them: in this document, else in another
specification or on another page of the same website, else in the official
specification of a vocabulary that GraphArch knows. A name without any such
page is text without a link, because its IRI may lead nowhere. In the PDF, a
link to another page of the website has the website's public address; when the
build does not know that address, the name is text there.

The CSS provides a fixed desktop ToC, an inline ToC on narrow screens, visible
keyboard focus, a skip link, code and table styling, and print rules. It uses
system fonts and local assets only. This initial implementation does not include
an automatic bibliography engine, definition panels, requirement indexing,
change annotations, or complete W3C/OMG publication-rule validation.

On desktop screens, drag the right edge of the table of contents to resize it.
The focused separator supports Left/Right arrow keys (Shift for larger steps),
Home/End for its minimum/maximum width, and double-click to reset. The browser
remembers the width across specification pages. On smaller screens the contents
remain in the document flow; printed output has no resize control.

## Large families: one specification page per ontology

Select `ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationPagesRenderer>` on a family publication target to
publish a collection of smaller standards-style HTML pages. The family overview
stays at `index.html`; each remaining logical component gets its own page. The
ontology-family documentor already supplies one component per ontology and one
per explicitly declared module, so this produces ontology and module pages
without guessing boundaries from filenames or splitting a generated HTML book.

```turtle
<urn:example:specification>
    ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationPagesRenderer> ;
    ga:destination "specification" .
```

Use this setting **instead of** the target's existing `ga:renderer` value;
conflicting renderer values are errors. All other scope, profile, authority,
status, date, and source hints keep their existing meaning. Then run
[`grapharch build`](publication-families.md#build-every-target).

Each ontology page has the familiar specification header, local numbered
sections, and a local contents list. Family navigation retains the module tree.
Each page is published as `<slug>/index.html`. An ontology page uses the
namespace prefix its family binds (`sh:declare`), so the `ekg-use-case` ontology
is published at `ekg-use-case/index.html`; other pages, such as modules and the
coverage appendix, use their titles. See
[page routes](../renderers/specification-pages.md#page-routes) for the rules and
for declaring a slug with `ga:pageSlug`. Links between documented terms point
to the page and anchor that own the referenced content; in-page anchors do not
depend on the route. Styles, images, page routes, and the shared
`search-index.json` use relative URLs and work beneath a GitHub Pages project
path. Rendering requires only the resolved plan and its
pinned KG, including when the original source files have been deleted.

This renderer publishes HTML **without compiling a PDF**. Use a separate PDF or
single-document specification target when a book is wanted. The existing
`specification` renderer still produces a single standards page and its PDF.
A companion marketing or guide website remains a separate `website` target.

## Standards publication requirements

A profile can require semantic sections independently of their titles and
numbering. The planner checks the sections selected for that target; content
elsewhere in the KG, in a different profile, or excluded by scope does not count.

```turtle
ex:release-profile a ga:Profile ;
    ga:requiredSectionRole "abstract", "scope", "conformance", "references",
        "terms", "symbols", "namespaces", "acknowledgements", "model", "examples" ;
    ga:requiredMetadata dct:title, ga:publisher, ga:notice,
        ga:publicationDate, ga:releaseVersion, ga:documentNumber ;
    ga:allowedPublicationStatus "Formal Specification" .

ex:scope-placement ga:sectionRole "scope" .
```

Section roles are explicit hints on placements, distinct from `ga:sectionKind`,
which controls structural presentation. Required metadata is identified by its
RDF predicate, including predicates from other vocabularies. Missing values and
empty literals fail planning. An optional status allowlist prevents a preview
from satisfying a release profile. Failures become KG diagnostics against the
observed revision; no incomplete publication plan is promoted.

Use separate draft and release profiles. Drafts can carry the full technical
content while an authority-assigned document number or release notice is still
unknown. Require those values in the release profile instead of inventing them.
When supplied, `ga:releaseVersion` and `ga:documentNumber` appear in the
specification header and PDF cover metadata.

## Front-matter notices

A target lists its notices with `ga:notice`. Each notice has a `ga:order` and
holds either one retained fragment (`ga:fragment`) or ordered copyright holders
(`ga:copyrightHolder`). A holder is written as "Copyright © years, name".

```turtle
ex:specification ga:notice ex:holders, ex:terms-notice .
ex:holders ga:order 1 ; ga:copyrightHolder ex:holder-1, ex:holder-2 .
ex:holder-1 ga:order 1 ; ga:holderName "Example Authority" ; ga:copyrightYears "2024-2026" .
ex:holder-2 ga:order 2 ; ga:holderName "Example Member, Inc." ; ga:copyrightYears "2025" .
ex:terms-notice ga:order 2 ; ga:fragment ex:legal-notices .
ex:legal-notices a ga:Fragment ;
    dct:title "Legal notices" ;
    ga:subject ex:publication ;
    ga:contribution ex:authored ;
    ga:format "text/markdown" ;
    ga:body "## Copyright\n\nCopyright © 2026 Example Authority.\n\n## Terms\n\nThe full source-owned legal terms go here." .
```

Specification HTML presents each fragment notice as a keyboard-accessible
disclosure, closed initially, and lists the copyright holders. The PDF sets all
notices in order on front-matter pages after the cover and before the contents.
The theme styles them; GraphArch adds no banner or wording of its own. Notices
are not numbered and do not appear in the contents. HTML and Markdown fragments
are supported; unsupported formats, ambiguous orders and missing fragments fail
the publication rather than silently omitting the notices.

## RDF files

A specification links its RDF files relatively; separate
[RDF renderer](../renderers/rdf.md) targets publish them, one file per RDF format,
from the collected RDF sources.

## W3C front matter

By default a specification follows the W3C convention: exactly one
`ga:sectionKind "abstract"` placement, then one `"status"` placement, before the
numbered sections. Family publications generate both from the target's
`dct:description` and `rdfs:comment`. A profile for another convention, such as
an OMG formal specification, sets `ga:w3cFrontMatter false`.

## Cover and metadata rows

Ordered `ga:metadataRow` rows give each value its label from the definitions.
Fields are `thisVersion`, `latestVersion` and the other publication links,
`releaseVersion`, `documentNumber`, `publicationStatus`, the contributor roles,
or `custom` HTML. When a target declares rows, the specification header shows
only those rows. A profile requires fields with `ga:requiredMetadataField`:

```turtle
ex:profile ga:requiredMetadataField "thisVersion", "latestVersion" .
```

The PDF cover is declared by the theme; see [PDF documents](../features/targets/typst.md).

For a ReSpec migration, the
[legal preamble collector](../collectors/legal-preambles.md) collects the
unique `details.preamble-section` block without running scripts or template
code. The DPROD live showcase reads that block from `respec/template.html` in
the same exact content commit as its ontology and shapes, through a collector
use in its controlling definitions. Its legal wording is not copied into
GraphArch's repository.

## Contents navigation and search

Both specification renderers provide collapsible contents branches, **Collapse
all** and **Expand all** controls, and a **Search & filter** dialog. Open search
with the button or **Ctrl K** / **Command K**; close it with **Escape**. Search
matches heading titles and, for paginated publications, page subject identifiers
and ontology/module context. Filters select ontologies, modules, or sections and
terms. Results are limited to the first 50 matches; refine the query to narrow
them down. This is a navigation index, rather than full-text body search.

The paginated renderer shares one search index across the family and loads it
when search is first opened. Its **Browse this family** disclosure loads a shared
navigation index only when expanded, instead of duplicating the full family tree
in every HTML page. Publications are bounded to 8,192 pages; navigation and
search index content is derived from the pinned plan. A failed index load is displayed as an error.
The single-page renderer indexes its document headings, including headings
omitted from the visible contents by `ga:tocDepth`. Links remain usable with
JavaScript disabled; collapse and search controls require JavaScript.

For a library of module books, each with its own PDF and chapter navigation, use
[the bookshelf renderer](bookshelves.md) instead of a family-wide specification.

## Publisher preface

Use `ga:sectionKind "preface"` for unnumbered publisher background or introductory
front matter. Its `ga:sectionRole` can be required by a standards profile just
like a numbered section. The specification includes it in navigation without
consuming a chapter number; the PDF starts it on a new page and keeps its
component heading unnumbered. The legal preamble remains a separate front-matter
fragment with its own presentation.
