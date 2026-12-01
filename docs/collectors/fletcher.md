---
title: Fletcher Diagrams
parent: Collectors
nav_order: 16
permalink: /collectors/fletcher/
grapharch:
  subject: urn:grapharch:docs:collectors:fletcher
---

# Fletcher diagrams

Keep editable [Fletcher](https://typst.app/universe/package/fletcher/) diagrams
with your [authored documentation](../documentable-things/authored-documentation.md).
GraphArch collects the Typst source, compiles it to a vector image in the
documentation stage, and retains that SVG in the graph. HTML and PDF use the
same retained image. A restored graph can publish without the diagram source or
Fletcher packages.

## Prepare the build environment

GraphArch embeds Typst 0.15.1 and uses its embedded fonts for diagrams. Install
the official Typst packages Fletcher 0.6.0, CeTZ 0.5.3, and oxifmt 1.0.0 into
a local cache. One way to populate the cache is to compile the sample below
once with Typst 0.15.1 on a connected machine:

```sh
export GRAPHARCH_TYPST_PACKAGES="/absolute/path/to/typst-packages"
typst compile --package-cache-path "$GRAPHARCH_TYPST_PACKAGES" diagram.typ diagram.svg
```

Make the same directory available to the GraphArch build, with the package
files beneath `preview/<name>/<version>/`. The GraphArch build reads these
packages locally. Package versions and their content digest are recorded in
the image provenance. The Typst CLI is only needed if you use it to provision
the cache or preview diagrams independently.

## Author and reference a diagram

Save this example as `docs/diagrams/src/diagram.typ`:

```typst
#import "@preview/fletcher:0.6.0": diagram, node, edge
#set page(width: auto, height: auto, margin: 5pt)
#diagram(
  node((0, 0), [Source]),
  edge("-|>"),
  node((1, 0), [GraphArch]),
)
```

Declare the source and image destination in your project definitions:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:manual> a ga:Project ;
    ga:contentSource "docs" ;
    ga:collector <urn:manual:diagram> .

<urn:manual:diagram> a ga:CollectorUse ;
    ga:collectorType ga:FletcherFileCollector ;
    ga:source "docs/diagrams/src/diagram.typ" ;
    ga:destination "docs/diagrams/out/diagram.svg" .
```

Both paths are relative to the project root. The destination must be under
the documentation content root and must have a single producer. Reference it
from Markdown in that root. Include an informative description because the
vector image draws its text as shapes.

```markdown
![Source flows into GraphArch](diagrams/out/diagram.svg)
```

Each source is a self-contained UTF-8 file up to 128 KiB and must compile to one
page. The diagram compiler exposes the source, the three pinned packages, and
embedded fonts. Local includes and external files are unavailable in that
compilation environment. The output passes the shared
[image validation and publication limits](images.md).
