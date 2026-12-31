---
title: Customising the standard theme
parent: Usage
nav_order: 3
permalink: /usage/standard-theme/
grapharch:
  subject: urn:grapharch:docs:usage:standard-theme
---
# Customising the standard theme

For theme selection, visual rules and HTML/PDF examples, start with the
[theme style guide](theme-style-guide.md) and [reference gallery](theme-gallery.md).

`grapharch build` gives every repository the same standard website: the
Documentation, Code, Data and Repository header tabs, each section's
generated sidebar and the
column footer. A few RDF statements in a
[site overlay](site-overlays.md) adjust it; everything they do not mention
stays generated. Every example below goes in `.grapharch/grapharch.ttl` after:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:example:overlay> a ga:SiteOverlay .
```

Image values (`ga:image`, `ga:favicon`) are a path to an SVG, PNG or JPEG file
in the repository, such as `docs/assets/logo.svg`, which the build publishes;
an HTTPS URL on a host allowed by `ga:remoteImageSource`; or a base64 SVG or
PNG `data:` URL.

## Without any statement

![The standard theme with a discovered logo and favicon](../assets/standard-theme/theme-default.png)

A build adopts a conventional logo and favicon when the repository has one:
the first of `logo.svg` or `logo.png` in `docs/assets/`, `docs/images/`,
`docs/`, `assets/` or the root becomes the header brand mark, and
`favicon.svg` or `favicon.png` in `docs/assets/`, `docs/`, `assets/` or the
root becomes the favicon. Hidden directories such as `.github/` are not
searched, and `.ico` files are not supported. A declared `ga:brandLogo` or
`ga:favicon` replaces the discovered file; this switches both off:

```turtle
<urn:example:overlay> ga:discoverBrandAssets false .
```

## Colours

![Accent, heading, header and footer colours](../assets/standard-theme/theme-colours.png)

Colours are tokens of a theme that refines `ga:RepositoryTheme`. Every screen
token of the [theme catalogue](https://ekgf.org/grapharch/data/ontologies/ga/other/ontology/themes.ttl/) applies, among
them `ga:accent`, `ga:linkColor`, `ga:headingColor`, `ga:inkColor`,
`ga:mutedColor`, `ga:ruleColor`, `ga:headerBackground`, `ga:footerBackground`
and `ga:footerColor` (the footer text).

```turtle
<urn:example:overlay> ga:theme <urn:example:brand> .
<urn:example:brand> a ga:Theme ; ga:baseTheme ga:RepositoryTheme ;
    ga:accent "#0b6e4f" ; ga:linkColor "accent" ; ga:headingColor "#123456" ;
    ga:headerBackground "#e9f3ee" ;
    ga:footerBackground "#10302a" ; ga:footerColor "#e8f0ec" ;
    ga:darkVariant <urn:example:brand-dark> .
<urn:example:brand-dark> ga:accent "#7fd1b0" ; ga:headerBackground "#101614" .
```

`ga:darkVariant` names colour and length tokens that replace the theme's when
the reader's system prefers a dark colour scheme; other tokens are an error.

## Typography

```turtle
<urn:example:brand> ga:screenFont "Georgia, serif" ;
    ga:screenBodySize "17px" ; ga:contentWidth "60rem" .
```

`ga:screenFont` is a CSS font stack for the website only; the reader's browser
resolves it. `ga:bodyFont` also sets the PDF font and must name a font
GraphArch can embed. `ga:screenBodySize` sets the base text size and
`ga:contentWidth` the width of the content column.

## Branding, title and tagline

![Title, tagline, header link and identity mark](../assets/standard-theme/theme-branding.png)

```turtle
<urn:example:overlay> dct:title "Harbour Docs" ;
    ga:tagline "Moor with confidence" ;
    ga:favicon "docs/assets/favicon.svg" ;
    ga:brandLogo <urn:example:logo> ;
    ga:identityMark <urn:example:umbrella> ;
    ga:headerLink <urn:example:blog> .
<urn:example:logo> a ga:BrandMark ; dct:title "Harbour" ; ga:url "./" ;
    ga:image "docs/assets/logo.svg" .
<urn:example:umbrella> a ga:BrandMark ; dct:title "Umbrella" ;
    ga:url "https://umbrella.example/" ; ga:image "docs/assets/umbrella.svg" ;
    ga:order 1 ; ga:edgeAnchor 0.5 .
<urn:example:blog> dct:title "Blog" ; ga:url "https://example.org/blog/" ;
    ga:order 1 .
```

The overlay's `dct:title` replaces the discovered site title, and `ga:tagline`
appears beside it (hidden on narrow screens). `ga:brandLogo` and
`ga:headerLink` fill the identity row above the tabs; up to four
`ga:identityMark` entries follow the controls, and `ga:edgeAnchor` places a
mark against the content column's edge as described in
[Project websites](project-websites.md). `ga:identityMark ()` leaves out the marks
of a theme.

## Footer

![Footer column, social link, copyright and note](../assets/standard-theme/theme-footer.png)

The footer shows the description of the project under its name;
`ga:footerDescription false` leaves it out. See
[Footer](project-websites.md#footer) for where the description comes from.

```turtle
<urn:example:overlay> ga:footerGroup <urn:example:contact> ;
    ga:footerNote <urn:example:note> ;
    dct:rights "Copyright 2026 Example" ;
    ga:socialLink <urn:example:github> .
<urn:example:contact> dct:title "Contact" ; ga:order 1 ;
    dct:description "Write to the harbour master." .
<urn:example:note> ga:order 1 ; dct:description "Built from *example* sources." .
<urn:example:github> ga:url "https://github.com/example" ;
    ga:iconName "github" ; ga:order 1 .
```

`ga:footerGroup` columns, with a `dct:description` or `ga:footerLink` entries,
follow the generated columns and the Related sites column of a
`ga:siteRegistry`. Social links, the `dct:rights` line and up to four
`ga:footerNote` paragraphs of inline Markdown open the footer's bottom row.
A `ga:siteFooter` replaces the generated columns, and its own notes come before
the overlay's. Every
footer, on every theme, ends with the GraphArch credit and provenance link;
no declaration removes it.
