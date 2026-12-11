---
title: Theme reference gallery
parent: Theme style guide
nav_order: 1
permalink: /usage/theme-gallery/
grapharch:
  subject: urn:grapharch:docs:usage:theme-gallery
---
# Theme reference gallery

Compare the same source content in every built-in house style. The website's
layout and the PDF's paged treatment can differ while retaining the content.
Read the [style guide](theme-style-guide.md) for the visual contract and
[Customising the standard theme](standard-theme.md) to make a house variant.

| Theme | HTML specimens | PDF edition |
| --- | --- | --- |
| `ga:RepositoryTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/repository/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/repository/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/repository/site/example-theme-guide.pdf) |
| `ga:ReaderTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/reader/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/reader/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/reader/site/example-theme-guide.pdf) |
| `ga:SpecificationTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/specification/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/specification/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/specification/site/example-theme-guide.pdf) |
| `ga:OverviewTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/overview/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/overview/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/overview/site/example-theme-guide.pdf) |
| `ga:EkgfTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/ekgf/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/ekgf/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/ekgf/site/example-theme-guide.pdf) |
| `ga:EkgfDocumentationTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/ekgf-documentation/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/ekgf-documentation/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/ekgf-documentation/site/example-theme-guide.pdf) |
| `ga:EkgfSiteTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/ekgf-site/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/ekgf-site/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/ekgf-site/site/example-theme-guide.pdf) |
| `ga:EkgfProjectTheme` | [Home](https://ekgf.github.io/grapharch/theme-gallery/ekgf-project/site/index.html) · [Reading page](https://ekgf.github.io/grapharch/theme-gallery/ekgf-project/site/guide/index.html) | [PDF](https://ekgf.github.io/grapharch/theme-gallery/ekgf-project/site/example-theme-guide.pdf) |

The documentation build generates these specimens with the same candidate
engine as the main website. They are actual GraphArch HTML and PDFs, not mockups.
The specification and overview rows use WebsiteRenderer to make website colour
and typography comparable; a specification document uses SpecificationRenderer
for its standards layout. Switching a theme alone does not switch the renderer.

## Build and inspect locally

From the repository root, with a built GraphArch executable:

```sh
python3 examples/theme-guide/build.py --output output/theme-gallery -- /path/to/grapharch
python3 -m http.server 8850 --directory output/theme-gallery
```

Open `http://localhost:8850/ekgf-project/site/` for the project theme, or use
the paths in `output/theme-gallery/report.json`. Pass `--theme ekgf-project`
before `--` for a focused build into a new output directory.

The corpus is original GraphArch example content under the repository's MIT
licence. Its source is in `examples/theme-guide/content/`; the builder changes
only the selected theme, output identity and explicit PDF setting. It retains
`documentation.nq` for each specimen. Do not edit the generated pages to change
the design: change the theme, renderer or specimen source and regenerate.
