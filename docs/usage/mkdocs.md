---
title: Import MkDocs sites
parent: Usage
nav_order: 23
permalink: /usage/mkdocs/
grapharch:
  subject: urn:grapharch:docs:usage:mkdocs
---
# Import MkDocs sites

MkDocs import is available in source builds from `main`. Check the release notes
before using these commands with a prebuilt binary.

Point GraphArch at an existing MkDocs repository:

```bash
grapharch build /path/to/repository --output output/imported-docs
```

When the repository contains `mkdocs.yml` or `mkdocs.yaml`, GraphArch imports its
instructions and collects the original Markdown and assets. It writes
`output/imported-docs/site/index.html` and `output/imported-docs/documentation.nq`.
The exported graph contains the selected sources, configuration, provenance,
and publication plan. Rendering that graph does not need MkDocs, Python, the
original repository, or its plugins.

A GraphArch configuration such as `.grapharch/grapharch.ttl`
[refines the imported website](site-overlays.md#refine-a-site-of-another-tool): its
title, theme, navigation, exclusions and more. A `ga:Project` with a `ga:target`
replaces the import. Invalid explicit configuration is an error; GraphArch does
not silently ignore it. Having both MkDocs configuration filenames is also an error.

## What is translated

| MkDocs source | GraphArch interpretation |
|---|---|
| `site_name`, `site_description` | Project title and default page description. A page's own description takes precedence. |
| `site_url` | Canonical publication URL, sitemap, and social URL metadata. Local links remain relative and work below a deployment prefix. |
| `repo_url` | Source repository identity and repository link. |
| `docs_dir` | Bounded content root, defaulting to `docs`, confined to the repository. |
| `exclude_docs`, `draft_docs` | Each line, a pattern of a `.gitignore` file, becomes a `ga:excludeSourcePattern`: the files are no pages and are not in the menu. A line that starts with `!` has no effect and is a warning, and so is a pattern that GraphArch cannot use, whose files are still shown. |
| `not_in_nav` | Accepted: it only silences a message of MkDocs. |
| `use_directory_urls: false` | A warning: a page always has the address of a directory, such as `guide/pruning/`. |
| Any other setting | An `mkdocs-option-not-used` warning. |
| `nav` | Ordered, nested, independent navigation entries; repeated placements of a page, custom labels, external HTTP(S)/email links, and page heading anchors are preserved. |
| No `nav` | Directory navigation, including supported `.pages` hints, without executing the awesome-pages plugin. `title`, `hide`, `nav`, and `collapse: false` are accepted; unknown options fail. |
| YAML frontmatter or native leading `title: ...` metadata | Page metadata, kept separate from the Markdown body. |
| `pymdownx.snippets.base_path` | Explicit local include roots, confined to the repository. |
| `pymdownx.snippets.auto_append` | Shared abbreviation dictionaries, retained as source-derived SKOS concepts. General-purpose automatic Markdown appenders are not supported. |
| Markdown, figures, local images, tabs, callouts, footnotes | Existing shared content collectors and HTML/PDF projections. |

The importer uses GraphArch's documentation layout. A Material, MkDocs, or
Bootswatch theme name produces an explicit presentation-substitution warning;
it does not cause GraphArch to execute or copy that theme.

The GraphArch theme follows a mapping table in RDF,
[`mkdocs-import.ttl`](https://ekgf.org/grapharch/data/ontologies/ga/other/ontology/mkdocs-import.ttl/): each
`ga:MkDocsMapping` names an MkDocs theme (`ga:mkdocsTheme`) or plugin
(`ga:mkdocsPlugin`), the theme that presents it (`ga:mappedTheme`) and screen
tokens such as `ga:contentWidth`. A listed plugin's mapping wins over the theme's.
The importer declares a theme for the website that refines the mapped theme with
those tokens and the palette's primary colour (`ga:MaterialColor`).

Material's presentation options become profile switches and footer content:

| Material option | GraphArch behavior |
| --- | --- |
| `navigation.tabs` | Primary navigation as header tabs, and `ga:sidebarFollowsTab true`: the sidebar lists only the active tab's section under its title; without it `ga:primaryNavigation false` |
| `content.tabs.link` | `ga:linkedContentTabs true`: remembers the selected tab label across pages, which is also the website default. |
| `navigation.sections` | `ga:sidebarSections true`: top-level sidebar entries as expanded sections |
| `navigation.indexes` | Section index pages (GraphArch's default) |
| `toc.integrate` | `ga:outlineInSidebar true`: the page outline ends the sidebar |
| `navigation.path` | Breadcrumbs; without it `ga:breadcrumbs false` |
| `navigation.footer` | Previous and next links; without it `ga:pageNeighbors false` |
| `search.highlight` | `ga:searchHighlight true`: following a search result highlights matching terms in the page. |
| `navigation.top` | GraphArch pages include a back-to-top control. |
| `palette` primary | Link and accent colour of the website's theme; `custom` keeps the mapped theme's |
| `extra.generator` | Ignored: every GraphArch footer ends with the GraphArch credit |
| `extra.social` | `ga:socialLink` icons in a footer group with `ga:socialLinks` |
| `copyright` | `dct:rights` of the profile, shown in the footer |
| `pymdownx.smartsymbols`, `mdx_emdash`, `smarty` | `ga:smartSymbols true`: `---` and `--` as em and en dashes, arrows, ©, ®, ™, ±, ≠ and fractions outside code |
| Page `icon` | `ga:heroIcon`: the bundled icon shown in the page's hero |
| Page `hide: [navigation, toc, path, footer]` | `ga:hiddenRegion` of the page: no sidebar, outline, breadcrumb trail or previous/next links on that page |

Other features are reported as warnings. Every page collected from Git shows
its last update and creation as relative times, with the date in a tooltip. Theme options that
GraphArch does not project are reported and retained in the source configuration.
Custom Jinja directories, CSS, and JavaScript require a source migration or
native GraphArch theme/renderer support. Supplying explicit GraphArch
configuration does not make those programs executable.

## Supported extensions and plugins

An extension is a name that selects something GraphArch already does. The
Python extension is never loaded, and no extension or option stops the build:
what GraphArch does not use becomes a warning for the whole project, with the
name of the extension.

| Extension | GraphArch behavior |
| --- | --- |
| `admonition`, `codehilite`, `def_list`, `fenced_code`, `footnotes`, `meta`, `tables`, `toc`, `pymdownx.caret`, `pymdownx.critic`, `pymdownx.details`, `pymdownx.highlight`, `pymdownx.keys`, `pymdownx.magiclink`, `pymdownx.mark`, `pymdownx.snippets`, `pymdownx.superfences`, `pymdownx.tabbed`, `pymdownx.tasklist`, `pymdownx.tilde` | Shown, with or without the extension; see [Markdown notations](markdown-notations.md) |
| `pymdownx.smartsymbols`, `mdx_emdash`, `smarty` | Typographic symbols, see `ga:smartSymbols` above |
| `md_in_html` | GraphArch's documented constructs, such as card grids |
| `sane_lists`, `pymdownx.betterem` | Nothing to do: GraphArch reads lists and emphasis by the rules of CommonMark |
| `abbr` | The dictionaries of `pymdownx.snippets.auto_append`; a definition in a page stays as written |
| `attr_list` | Names of headings, and attributes of icons, figures and colour schemes; others stay as written |
| `pymdownx.emoji` | Icons such as `:material-eye:`; emoji such as `:smile:` |
| Any other extension, such as `pymdownx.progressbar` or `pymdownx.arithmatex` | Not shown: the text stays as written |

An option that GraphArch does not use, or whose value it cannot read, is an
`mkdocs-option-not-used` warning; an extension that it does not show, or only
in part, is an `mkdocs-extension-not-shown` warning. A `mkdocs.yml` that is no
valid YAML is an error.

Material for MkDocs configurations import unchanged. Each plugin is read as
data, mapped to a GraphArch capability, or reported with a typed warning; a
plugin never fails the import and is never executed:

| Plugin | GraphArch behavior |
| --- | --- |
| `search` | Built-in local search; `lang` and other options are warnings |
| `awesome-pages` | Directory navigation from `.pages` and `.pages.yaml` |
| `include-markdown` | Bounded include collector |
| `exclude` | Each `glob` becomes a `ga:excludeSourcePattern`; `regex` is a warning |
| `build_plantuml` | One `ga:PlantUmlFileCollector` use per `.puml` file under `diagram_root`/`input_folder`, written to the plugin's `output_folder`; rendering is local, no server is contacted. With `theme_enabled`, the same use also renders `<name>_dark.svg` with the `theme_light` include replaced by `theme_dark` (`ga:darkDestination`, `ga:lightThemeInclude`, `ga:darkThemeInclude`) |
| `git-revision-date-localized` | Git provenance; display options are warnings |
| `exclude-search`, `kroki`, `gen-files`, `redirects`, `social`, `tags`, unknown plugins | Warnings (`mkdocs-native-equivalent`, `mkdocs-not-executed`, `mkdocs-presentation-substitution`) |

Material's Python YAML tags are read as data, never imported:
`!!python/name:material.extensions.emoji.to_svg`,
`!!python/name:material.extensions.emoji.twemoji`,
`!!python/name:pymdownx.superfences.fence_code_format` (Mermaid custom
fences) and `!!python/object/apply:pymdownx.slugs.slugify` with its `kwds`.
Any other tag drops its option with an `mkdocs-unknown-yaml-tag` warning.
`extra` keys other than `generator` and `social`, `extra_css`, `extra_javascript`, `hooks` and `theme.custom_dir` are
never injected, rendered or executed; each entry is a warning that names the
native equivalent where one exists.

Image URL fragments are presentation hints. `#only-light` and `#only-dark`
show an image in one colour scheme only, like the `{ .only-light }` attribute
list. `#darkable` pairs an SVG with its `_dark` sibling, the name
`build_plantuml` gives a themed rendition: the light file shows in the light
scheme and the dark file in the dark scheme. When no `_dark` sibling exists,
the image shows in both schemes and an `image-dark-variant-missing` warning is
recorded. Both files are ordinary collected image references.

An `<object type="image/svg+xml" data="...">` diagram may carry `width`,
`height`, `title` and `aria-label`. Its fallback content, limited to text and
simple inline markup, becomes the diagram's text alternative. A diagram
without a stylesheet is inlined in the page as an SVG with `role="img"`, its
IDs namespaced per diagram, and its links resolved like page links. A diagram
with a `<style>` element stays an isolated `<object>` document, so its rules
cannot restyle the page.

For shared abbreviations and snippets:

```yaml
markdown_extensions:
  - abbr
  - pymdownx.snippets:
      base_path: [., docs]
      check_paths: true
      auto_append: [abbreviations.md]
```

`abbreviations.md` must contain standard `*[TERM]: Meaning` declarations.
A term declared again keeps its later meaning, as in MkDocs, and the
redefinition is recorded as an `abbreviation-redefined` warning. Missing
include files, ambiguous include roots,
cycles, traversal, and unsafe source assets fail before publication.

## Unsupported behavior is reported

Nothing is executed while interpreting the configuration. A setting, plugin,
Markdown extension or option that GraphArch does not use is a warning that names
it, so the author can remove it or express the intended behavior in source-owned
GraphArch configuration. The file that `INHERIT` names is not read.

A configuration that cannot be read is an error: one that is not valid YAML, has
YAML aliases, has no `site_name`, or names a documentation directory outside the
project.

Ordinary project metadata and MkDocs build/development settings that do not map
to a GraphArch presentation are retained with an explicit warning. The original
configuration and its content digest are kept in the graph; successful import
warnings are also graph records. A successful import is not a claim of arbitrary
MkDocs plugin compatibility or pixel-identical theme reproduction.


## Inline content tab URLs

A website page can contain one inline tab group. GraphArch publishes each tab
at a child path of the page, using the tab label in kebab case. For example,
`Business & Management Audience` becomes `business-and-management-audience/`.
To choose a different slug, write `=== "Business & Management Audience" {#business}`.
Slugs must be unique on the page and cannot collide with an authored route.

GraphArch remembers the label a reader selects. When they follow a link to
another page with that label, the page opens at that tab's URL. An explicit
tab URL or a link to a heading within a tab takes precedence.
