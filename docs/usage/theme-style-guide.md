---
title: Theme style guide
parent: Usage
nav_order: 4
permalink: /usage/theme-style-guide/
grapharch:
  subject: urn:grapharch:docs:usage:theme-style-guide
---
# Theme style guide

A theme is a named house style, shared by its HTML and PDF publications.
Choose the theme for the audience, then choose the renderer for the deliverable.
The theme does not confer approval status, change source meaning, or turn a
website into a normative specification.

Start with the [reference gallery](theme-gallery.md), which renders the same
content with every built-in theme. To change colours, typography, branding or
footer content, follow [Customising the standard theme](standard-theme.md).
For scope, audiences and multiple deliverables, see
[Publication families](publication-families.md).

## Choose a theme

| Theme | Website contract | PDF contract |
| --- | --- | --- |
| `ga:RepositoryTheme` | Standard repository shell: section tabs, generated navigation, resizable sidebar and column footer. Default outside the EKGF organization. | Inherits Reader typography and cover. |
| `ga:ReaderTheme` | Standard repository layout with the Reader palette. | Reading-oriented A4 edition with slate/teal accents, running headers and linked contents. |
| `ga:SpecificationTheme` | Standard repository layout with specification theme tokens. Use the specification renderer for a specification layout. | Standards-oriented typography, cover, numbering and metadata presentation. |
| `ga:OverviewTheme` | Standard repository layout with overview theme tokens. | A more spacious overview cover and introductory presentation; body tokens inherit from Reader. |
| `ga:EkgfTheme` | EKGF community identity and umbrella/project header; shared footer and branded documentation body. | Reader-derived typography; publishing authority remains explicit. |
| `ga:EkgfDocumentationTheme` | EKGF documentation layout with top-level tabs, reading navigation and the logo-aligned right-hand rule. Default for EKGF-owned repositories. | Reader-derived typography. |
| `ga:EkgfSiteTheme` | The ekgf.org website on the standard repository layout: the EKGF logo and wordmark, the site's sections and the OMG mark in one header row; a landing page spans the window under the EKGF gradient hero with an orange primary action; Roboto; feature sections as icon-tile cards, testimonial sections with a quotation mark per card, a tinted closing section; marketing pages (`frame: marketing`) with the ekgf.org type scale, cards, buttons, muted panels and gradient callouts; a colour scheme toggle; and the EKGF footer with the Connect icons, the CC BY-SA 4.0 badge and the EDMA copyright. | Reader-derived typography. |
| `ga:EkgfProjectTheme` | EKGF project layout: landing and introduction heroes, authored sections, cards and project navigation. Generated repository sections retain their navigation layout. | Reader-derived typography; all authored content stays in reading order. |

These are eight named configurations, not eight unrelated design systems.
`RepositoryTheme`, `SpecificationTheme`, `OverviewTheme` and `EkgfTheme` inherit
from Reader; `EkgfProjectTheme` inherits from EKGF. The documentation variant
and the EKGF site theme inherit Reader and declare their own EKGF branding. Consumer themes use
`ga:baseTheme` to inherit a built-in style and override selected tokens.
The authoritative values and lineage are in the
[theme catalogue](https://ekgf.org/grapharch/data/ontologies/ga/other/ontology/themes.ttl/).

## Identity and Alignment

A page has a shared grid, not a separate width chosen by each content block.
Within a project page, the hero container, section containers, project navigation
and footer share the same left and right edges. Prose may use a shorter reading
measure inside that column; tables and code may use the whole column. A page
must not become wider merely because it starts with a list, code block or table.

Documentation layouts also reserve space for navigation and the page outline.
Align the site's title and rail text on their grid line, and content and primary
tabs on the content grid line at the sidebar's default width. Resizing the
sidebar moves the content and the footer grid. It must not move the tabs of an
umbrella header: the saved width applies to every site on the same origin,
including pages without a sidebar. Those pages ignore the saved width
altogether. A gallery has no sidebar and uses the whole container, from the
site title's line to the right content edge. Do not apply landing-page width
rules to sidebar layouts.

EKGF's orange symbol may overhang the wordmark's left alignment. `ga:edgeAnchor`
defines which fraction of a brand image lies inside its alignment edge. The OMG
mark's divider is the matching right-hand anchor, not the image's outside edge.
The EKGF content rule uses `ga:contentEdgeRule`. On wide project and
documentation layouts it aligns with that divider. Compact layouts omit the
decorative rule and keep the full partner mark inside the header where shown. The rule is
not a navigation control and must not intercept pointer events.

Declare logos as `ga:BrandMark` resources. Keep accessible names, source images,
URLs and rights notices with them; do not replace a logo with invented initials
or distort its aspect ratio. Umbrella identity describes the community, while
the site's own title identifies the current project.

## Typography, colour and spacing

- Use theme tokens for body and heading fonts, sizes, colours and content width.
  `ga:screenFont` affects the browser; `ga:bodyFont` also affects the PDF and must
  name an embeddable font.
- Keep heading levels semantic and consecutive. A desired visual size is not a
  reason to skip a heading level or make prose a heading.
- Keep a readable prose measure inside the shared column. Code is literal and
  must not inherit smart-symbol substitution or ordinary prose hyphenation.
- Use accent colour for emphasis and actions, muted text for secondary content,
  and rules for grouping. Colour alone must not communicate status.
- Use the selected theme's spacing rhythm. Add space between sections rather
  than inserting empty source paragraphs or manual line breaks.
- Test light, dark and system colour preferences. A theme's `ga:darkVariant`
  replaces supported colour and length tokens; it is not a separate content tree.

## Hero variants

A landing hero introduces a project: a centered title, short supporting copy
and a small number of clear actions. The EKGF project style draws on the EKGF
homepage's colour, typography and action hierarchy. It is appropriate for a
homepage, not a repeated full-screen obstacle before every guide.

Use an introduction hero for interior project pages. It is left aligned with
subsequent sections and has a lower visual emphasis. EKGF documentation pages
present an introduction hero as a restrained theme-card banner. Their landing
hero is a compact gradient panel inside the reading grid, with a smaller title
and less vertical spacing than the EKGF project homepage. Ordinary
repository documentation need not have a hero at all.

The first paragraph and links are authored content, not generated marketing
copy. `ga:heroKind` (or the Markdown `grapharch.hero` hint) selects `landing` or
`introduction`. Section headings retain their document meaning when presented
as panels or cards. See [Project websites](project-websites.md).

## Components and navigation

| Component | Visual and interaction rule | PDF treatment |
| --- | --- | --- |
| Navigation | Show the current page; use descriptive labels and semantic links. Navigation, the menu of repository families and search must remain keyboard usable. | Linked contents and bookmarks, not a printed copy of the browser header. |
| Cards | A short heading, useful description and an identifiable destination. Card grids collapse to a single column on narrow screens. | Content remains in document order; card arrangement is not a reading-order dependency. |
| Tables | Preserve headers and captions. Keep wide data within a scroll container on screen. | Typeset within the page; check column widths and page breaks. |
| Code | Preserve literal text, whitespace and language highlighting; do not expand identifiers into prose. | Monospaced source with readable wrapping and no clipped lines. |
| Notices | Retain a textual label or explanation, even when colour or an icon is present. | Include the full notice in reading order. |
| Tabs and disclosure | Each control has a label and visible focus. Content must remain reachable with the keyboard. | Include all relevant content; a hidden browser panel must not disappear from the edition. |
| Actions | The main action is visually prominent; secondary actions are quieter. Keep link text meaningful outside its immediate context. | Labelled hyperlinks in reading order. |

Logical publication concepts already live in GraphArch's vocabulary: navigation,
page regions, branding, footers, fragments, covers and presentation hints.
CSS selectors and layout offsets are implementation details. A separate reusable
UI ontology is not required to select or customise these components.

## Footer

Close the content with a visually distinct but restrained footer surface.
Use `ga:footerBackground` and `ga:footerColor` to customise it, not per-page CSS.
Columns share the page grid; the legal/credit area has its own thin divider and
centered notes. The footer must remain legible in both colour schemes.

Community links, social links and rights statements are publication data.
Do not invent a licence or publisher from a selected theme. Keep identity-mark
credits accessible, and keep the generated PDF download visible in the site's
navigation even when a footer credit is disabled.

## Accessibility and responsive behaviour

Check at least a wide desktop, a typical desktop and a narrow mobile viewport.
Text and tables must not force the whole page to scroll horizontally. Menus,
search, project switching and sidebar resizing require keyboard checks as well
as screenshots. Focus must be visible on controls, without outlining the entire
page when the reader clicks prose.

Use descriptive page titles, image alternatives, semantic headings and labelled
controls. Test contrast in both colour schemes and respect reduced-motion
preferences. Avoid relying on hover to reveal the only route to content.
A screenshot is evidence of appearance, not proof of accessibility.

## PDF editions

Website targets generate a companion PDF by default. EKGF publications should
retain that edition and its visible download unless the publication explicitly
requires a different PDF target. Site-wide disabling through
`ga:disableRenderer ga:TypstRenderer` overrides the paired-PDF setting; do not
mistake a successful HTML build for proof that a PDF was produced.

A paired PDF contains the same selected publication content, adapted to paged
reading. It need not reproduce full-width heroes, browser menus or card grids.
Theme tokens control the cover, paper, margins, fonts, contents, running headers,
footers, numbering, tables and code. Theme selection and publication metadata are
separate: title, authority, status, date and licence must come from the graph.

Each gallery specimen explicitly enables its paired PDF and checks the download
link and PDF artifact. For publications requiring tagged-PDF conformance, declare
`ga:requiredPdfStandard ga:PdfUa1` and satisfy its requirements; merely choosing
a theme does not declare or prove accessibility conformance.

## Verification and maintaining this guide

The [reference gallery](theme-gallery.md) uses one small source corpus across
every theme, with a landing page, interior page, headings, lists, links, cards,
code and a table. Its build fails when HTML, the linked PDF or the retained graph
is missing. Theme-catalogue coverage is checked in
`packaging/tests/test_theme_guides.py`; a new built-in theme needs both a guide
entry and a specimen.

Use the existing [browser checks](../other/contribute/ai-agents.md#browser-checks)
in `tests/browser/` for project content widths,
feature/resource cards, repository navigation, colour schemes and PDF links.
The EKGF project and documentation edge-rule checks measure the rule against
the content edge and OMG divider at wide and compact sizes. Run the
documentation check on both the landing and reading specimens.

For a visual change, inspect real HTML in a browser and render the generated PDF
pages to images. Check a cover and representative body pages for clipping,
missing glyphs, unreadable code, broken links and inappropriate page breaks.
Keep screenshots as review evidence, not as a second implementation. Update the
guide, native specimen and regression check together when a design rule changes.
