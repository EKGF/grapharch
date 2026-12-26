---
title: Image
parent: Collectors
nav_order: 9
permalink: /collectors/images/
grapharch:
  subject: urn:grapharch:docs:collectors:images
---

# Image Collector

The Image Collector retains supported PNG, JPEG, and SVG images, including
their bytes, identity, source revision, and digest. The same image can then
appear in HTML and PDF after the original source is removed.

## What it documents

Images illustrate [Markdown pages and guides](../documentable-things/authored-documentation.md)
and [published specifications](../documentable-things/published-specifications.md).
They can also supply a publication's product logo.

## Include an illustration

```markdown
![Product lifecycle](https://example.org/assets/lifecycle.svg)
```

A remote image is used only when its host is on the publication's
[remote image allowlist](#remote-images). Supported Markdown collection
workflows then collect the referenced image separately.
Repository Markdown can resolve a relative path such as
`../assets/lifecycle.svg` within the selected Git revision. Rendering restores
the retained bytes without fetching the image again. Supply meaningful
alternative text. SVG validation rejects active content and external references.

A `<style>` element may use `url()` only for a same-document fragment such
as `url(#gradient)`, or for a base64 `data:` URL of a font or a PNG, JPEG,
GIF or WebP image. A build removes each other style rule, such as an
`@import` or an `@font-face` that loads a web font, keeps the rest of the
stylesheet, and reports an `svg-external-style-dropped` quality issue naming the
file. An image that still fails validation is not published: its references
show their alternative text, and the build reports `invalid-image-skipped`. The
[build policy](../usage/build-policy.md) decides whether these issues fail the
build.

## Use source-local images

A local website source tree can keep illustrations beside its canonical Markdown:

```markdown
![Product lifecycle](assets/lifecycle.svg)
```

The website collector discovers SVG, PNG, and JPEG files beneath the documentation
root and retains them as bounded binary assets. Relative Markdown image paths
resolve from the Markdown file's directory; their canonical paths must stay
inside that root. An image that cannot be published, such as a missing file, a
path escaping the root, one with a query string or fragment identifier, or an
unsupported format, does not stop the build: the page shows its alternative
text, and an `image-unresolved` quality issue names the page. The same source file can supply website
and PDF profiles, including selected section fragments, without fetching an
absolute production URL. Rendering reads the validated bytes from the pinned KG.

A standalone local `MarkdownFile` uses its parent directory as the image root.
Embedders collecting standalone inputs can retain a corresponding image with
`LocalImageFile::new(project, root, path).await?`; the full website pipeline
schedules discovered images automatically. HTTPS requests keep their independent
collector and asset-factory behavior. Each encoded image may contain up to **8 MiB**. A publication may retain up to
**32 MiB** of image bytes in total. Raster images must also fit within 8192
pixels on either edge and 16,777,216 pixels overall; decoding is capped at
64 MiB. These independent limits allow ordinary photographic illustrations
while rejecting oversized or compressed image bombs. Local and HTTPS collection
and rendering from an exported graph enforce the same limits. SVG-content
validation remains mandatory.

## Configure a product logo

Publication definitions configure an explicit image job:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <urn:example:> .

ex:project ga:collector ex:logo-source .
ex:logo-source a ga:CollectorUse ; ga:collectorType ga:ImageCollector ;
    ga:source "assets/product.jpg" ; ga:sourcePath "assets/product.jpg" ;
    ga:asset ex:logo .
ex:logo dct:title "Example product" .
ex:specification ga:productLogo ex:logo .
```

`ga:sourcePath` starts at the source root, in whatever directory of the
repository the definitions are: `.grapharch/`, `docs/` or the root itself. For
definitions kept outside the sources, it starts at the directory of the
definitions file. The chapter of a figure without its file keeps the caption,
and the quality report names the path.

This uses the configured publishing workflow of an
[exact-revision build](../usage/publication-pipeline.md#exact-revision-builds);
it is not a standalone `--kind image` CLI command or automatic family-build
discovery. Product logos are separate from authority logos and render at 100
CSS pixels in the specification header. Images referenced by configured
Markdown are collected from the same pinned commit without a separate job.

## Interactive SVG navigation

Request interactive presentation when an SVG contains authored navigation links:

```markdown
![Maturity structure](assets/structure.svg "grapharch:interactive-svg")
```

A website publishes this diagram in an isolated SVG object. Its source-owned
links are checked against the publication's routes and anchors, then projected
relative to the publication root. Links open the surrounding page. SVG styles
remain isolated from the documentation page. The publication theme controller
projects its selected color scheme into the SVG's authored
`prefers-color-scheme` media rules, including compound and nested queries.
The original SVG retained in the graph is unchanged.

The original SVG stays unchanged in the KG and remains available as an ordinary
image. A separate content-addressed SVG supplies website navigation. PDF uses
the same original diagram as a static image. Missing link targets, unsupported
SVG content, and non-SVG interactive images fail publication. Safe legacy SVG
`<object>` authoring receives the same interactive intent during collection.

## Light and dark illustrations

Keep distinct authored variants together:

```markdown
![Structure](assets/structure-light.svg){.only-light}
![Structure](assets/structure-dark.svg){.only-dark}
```

Both assets remain in the graph. Website presentation selects the matching
color scheme; PDF chooses light and untagged images. Ordinary image titles are
preserved, including when presentation hints are combined. The explicit
`grapharch:interactive-svg;only-light` shorthand also combines interaction and
color intent.

An inline SVG whose root element has the class `ga-viewport-wide` is shown
only on screens at least 768 pixels wide, and one with `ga-viewport-narrow`
only on narrower screens. A page can place both variants of a diagram, such as
a wide layout and a stacked one, one after the other.

Image references expose `ga:imagePresentation` and `ga:imageColorScheme` triples.
Normalized Markdown stores combined options and ordinary titles in typed
`grapharch:image { ... }` data so they survive export and restoration without
reopening authoring files.

## Remote images

GraphArch never fetches or links images from arbitrary hosts. A profile, or a
theme of its lineage, lists the hosts it allows, like Next.js
`images.remotePatterns`. The list is empty by default:

```turtle
<urn:example:profile> ga:remoteImageSource <urn:example:photos> ;
    ga:remoteImageDelivery "link" .
<urn:example:photos> a ga:RemoteImageSource ;
    ga:hostPattern "images.example.org" ;   # or "*.example.org"
    ga:pathPrefix "/photos/" .              # optional
```

- **Allowed hosts.** Only credential-free HTTPS URLs without an explicit port
  match. With `ga:remoteImageDelivery "link"`, the default, the website links
  the image at its source URL, query parameters such as `?w=1200` included.
  With `"vendor"`, the website serves the copy fetched at collection, so
  readers never contact the image host.
- **PDF.** A PDF always embeds the fetched copy, so it is complete offline.
- **Fetching.** Fetching uses HTTPS only, with a 10 second connect timeout, a
  30 second overall timeout, at most three redirects, an 8 MiB cap and PNG,
  JPEG or SVG content. SVG goes through the same validation as local SVG. An
  image that cannot be fetched, such as from an unreachable host, is reported
  as a `remote-image-unavailable` warning and not embedded; a linked image
  still links. `--fail-fast` builds stop.
- **Cache.** Fetched images are kept by content hash in
  `GRAPHARCH_CACHE_DIR`, `$XDG_CACHE_HOME/grapharch` or `~/.cache/grapharch`.
  Each record holds its source URL, fetch date, digest and content type, and
  the graph records the same provenance. `--offline` and pinned builds read
  only this cache. An uncached image is reported (`remote-image-not-cached`)
  and not embedded. A linked image still links.
- **Disallowed hosts.** A remote image from any other host is not loaded:
  its alternative text remains, and the build reports a
  `remote-image-disallowed` quality issue. The reference is recorded as a
  `ga:DisallowedRemoteImage`. `--strict` builds then fail; `--fail-fast` builds
  stop.
- **Status badges.** Badges such as shields.io are linked regardless of the
  allowlist and never fetched.
- **Every source.** Local and pinned-Git Markdown follow the same rules: one
  collection pass requests each remote image, after badges and disallowed
  hosts are excluded.
- **SVG.** An SVG may reference remote images only through `<image href>` to
  an allowed HTTPS host. Every other external reference is rejected. A PDF
  does not draw such nested remote images.

An MkDocs import allows the hosts its mapped theme uses, declared in the
[MkDocs mapping table](../usage/mkdocs.md).
