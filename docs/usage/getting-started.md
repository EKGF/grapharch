---
title: Getting Started
layout: default
parent: Usage
nav_order: 1
grapharch:
  subject: urn:grapharch:docs:topic:usage:getting-started
permalink: /usage/getting-started/
---

# Getting started

GraphArch is a native command-line executable. Choose one installation method
below; uv is the recommended option. Python packages include the executable
and need no Python dependencies or Rust compiler.

Every release is on GitHub, npm and Homebrew at once. PyPI (uv, pip and pipx)
and crates.io (Cargo) get the newest release once a day, so they can be up to a
day behind and don't have every version.

## Install with uv

Install [uv](https://docs.astral.sh/uv/getting-started/installation/), then:

```sh
uv tool install grapharch
```

Run once in an isolated environment without a persistent tool installation:

```sh
uvx grapharch --help
```

For a uv-managed project, add it to the project's development dependencies:

```sh
uv add --dev grapharch
uv run grapharch --help
```

Commit `uv.lock` to keep the project's tool version reproducible.

Upgrade an installed tool with `uv tool upgrade grapharch`. If the command is
not on your `PATH`, run `uv tool update-shell` and restart your terminal.

## Install with pip

In an activated Python virtual environment:

```sh
python -m pip install grapharch
```

Upgrade with `python -m pip install --upgrade grapharch`. On Windows you can
use `py -m pip` instead of `python -m pip`.

## Install with pipx

For an isolated installation using pipx:

```sh
pipx install grapharch
```

Upgrade with `pipx upgrade grapharch`.

## Install with Homebrew

On macOS (Apple silicon) or Linux, use the
[EKGF tap](https://github.com/EKGF/homebrew-tap):

```sh
brew install ekgf/tap/grapharch
```

Upgrade with `brew upgrade grapharch`.

## Download a standalone executable

Download the ZIP for your system from
[GitHub Releases](https://github.com/EKGF/grapharch/releases). Check its
SHA-256 checksum against the adjacent `.sha256` file, extract the archive,
and put `grapharch` (or `grapharch.exe` on Windows) in a directory on your
`PATH`. No Python, Node.js or Rust installation is needed.

Choose the archive ending in the target from the platform table below.
To upgrade, replace the executable with the one from the desired release.

## Install with Cargo

With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) installed,
download the prebuilt executable:

```sh
cargo binstall grapharch
```

To compile and install the published Rust crate instead:

```sh
cargo install grapharch --locked
```

Cargo installs into `~/.cargo/bin`; ensure that directory is on your `PATH`.
Compiling requires a Rust toolchain and the tool's build prerequisites;
see the contributor guide linked below.

## Install with npm

For a Node.js project:

```sh
npm install --save-dev @ekgf/grapharch
npx grapharch --help
```

For a global installation:

```sh
npm install --global @ekgf/grapharch
```

The npm package requires Node.js 20 or newer and installs the native
executable through an exact-version platform package. Keep optional
dependencies enabled. It does not download a replacement or compile at runtime.
Upgrade a project with `npm install --save-dev @ekgf/grapharch@latest`, or a
global installation with `npm install --global @ekgf/grapharch@latest`.

## Supported platforms

Prebuilt executables, Python wheels and npm platform packages share this matrix:

| System | CPU | Archive target | Requirement |
| --- | --- | --- | --- |
| Linux | x64 | `x86_64-unknown-linux-gnu` | glibc 2.28 or newer |
| Linux | ARM64 | `aarch64-unknown-linux-gnu` | glibc 2.28 or newer |
| macOS | Apple silicon | `aarch64-apple-darwin` | macOS 11 or newer |
| Windows | x64 | `x86_64-pc-windows-msvc` | Native Windows executable |
| Windows | ARM64 | `aarch64-pc-windows-msvc` | Native Windows executable |

Intel Macs, musl-based Linux distributions and 32-bit systems have no prebuilt
package. Python installation requires Python 3.10 or newer. Unsupported platforms
and missing native packages are installation errors.

## Check the installation

```sh
grapharch --version
grapharch --help
```

If the command is not found, check that its installation directory is on your
`PATH`. For an npm project installation, use `npx grapharch`.

For repeatable builds, pin the same released version in every environment. With
uv, pip, pipx and Cargo, choose a version that is on PyPI or crates.io:
`uv tool install grapharch==X.Y.Z`, `uvx grapharch==X.Y.Z --help`,
`python -m pip install grapharch==X.Y.Z`, `pipx install grapharch==X.Y.Z`,
`cargo binstall grapharch --version X.Y.Z`,
`cargo install grapharch --version X.Y.Z --locked`, or
`npm install --save-dev --save-exact @ekgf/grapharch@X.Y.Z`.

For source builds, see [Contributing](../other/contribute/rust.md#build-from-source).

## Start without configuration

OWL class diagrams use the native Rust renderer from
[owl-uml-class-diagram](https://github.com/EKGF/owl-uml-class-diagram).
They require neither Java, PlantUML nor Graphviz. A configured publication
profile or [site overlay](site-overlays.md) can turn class diagrams off.

Authored PlantUML diagrams still require Java and a `plantuml` launcher on
`PATH`. The GraphArch GitHub Action installs these tools during setup. See
[OWL class diagrams](../features/owl-class-diagrams.md#turn-class-diagrams-off)
and [GitHub Actions](github-actions.md#runners-without-fontconfig-fonts-or-temurin-downloads).

```sh
grapharch build ./ontology.ttl
grapharch build ./my-project --output output/preview
grapharch build ./my-project --site-url https://example.org/my-project/
# From a directory containing Markdown or RDF:
grapharch build
```

GraphArch needs the public address of a deployed website for its canonical
links, its sitemap and the cards that messaging apps show for a link. It
[finds the address itself](project-websites.md#the-public-address) on GitHub
Pages, Netlify, Vercel, Read the Docs and GitLab Pages. For any other host, pass
the full public URL with `--site-url`, including any path prefix and the final
slash, or state it with `ga:publicationUrl`. `--site-url` takes precedence.

To see your changes while you write, run
[`grapharch serve`](local-preview.md) instead: it serves the website on your
computer and rebuilds it on every change.

### Where the files go

The build prints the directory it writes to and the page to open. Without
`--output` that is `.grapharch/output/` in the source directory, or in the
directory of a source file, so open `.grapharch/output/site/index.html`. With
`--output output/preview` it is `output/preview/site/index.html`.

The output also contains `documentation.nq`: source content,
provenance, inferred publication definitions, and the resolved plan. HTML is
rendered from that graph, so it can be restored without the source files.

`.grapharch/` holds two more files, which belong in version control:

| File | Content |
| --- | --- |
| `.grapharch/.gitignore` | The line `/output/`, which keeps the generated files out of version control. GraphArch adds it when it is missing and leaves the other lines alone. |
| `.grapharch/grapharch.ttl` | The [configuration](site-overlays.md). GraphArch creates it together with the directory when the repository has no configuration. It then has only comments, with examples, and changes nothing. |

A configuration file that you delete does not come back. With `--output`,
GraphArch creates none of these files. Use it in CI, where
[uploads skip hidden directories](build-policy.md#use-it-in-ci), and for a
source directory that cannot be written to.

### The same sources make the same website

Two builds of one commit with the same GraphArch write the same pages, byte for
byte, in any directory. The same holds for `documentation.nq` and `manifest.yaml`.

A build without a `ga:Project` calls the project
`urn:grapharch:project:<owner>/<name>`, after the Git remote `origin`. It does not
matter whether the remote uses HTTPS or SSH, and a user name, password or token
in it is never published. Without Git, the repository URL in a package manifest
gives the name. Without that too, it is `urn:grapharch:project:local`. A fork has
its own remote, so its project has another name.

The pages do change when a build finds something else outside the commit:

- live data of the code host, such as star counts, unless you use `--offline`;
- the history that a shallow clone does not have, such as the dates of older
  changes;
- changed files that you have not committed;
- the versions that a
  [repository publications collector](../collectors/repository-publications.md)
  reads, with the time at which it read them.

The default output directory, `.grapharch/output/`, is GraphArch's own: a build
replaces whatever an earlier build left there. A directory that you choose with
`--output` belongs to one project: a build replaces the earlier output of the
same repository, and stops when the directory holds the output of another one.
In both, a build stops rather than delete a file that no build wrote.

Supported inputs are Markdown and RDF in `.ttl`, `.rdf` (RDF/XML), `.nt`, `.nq`,
`.trig`, and `.n3` files. Local images are collected as assets. No frontmatter,
GraphArch vocabulary, or extra ontology annotations are needed. Markdown titles
come from frontmatter when present, otherwise the first heading or filename.
A single ontology's label supplies the site title; otherwise GraphArch uses the
home page title or directory name. RDF definitions and relationships come from
the supplied graph; missing descriptions are not invented. Shared subjects are
documented once, using statements from all collected RDF files.

The default website uses neutral styling and navigable pages. `README.md` or
`index.md` is the home page; an RDF reference or generated contents page supplies
the home page when neither exists. Git provenance is collected for checkouts.
No publishing authority, approval status, release date, or license is assumed.

Discovery is deterministic and selects at most 16,384 source files by default;
`--max-sources` (or `ga:maxDiscoveredSources` on a configured project) changes
that bound. The files beyond it are left out and reported as one quality issue:
the files that define the website and those of its root folder are kept first,
then the others in path order.
Hidden directories, underscore-prefixed entries, `node_modules`, `target`,
`dist`, `build`, `output`, `vendor`, `venv`, and the selected output directory
are excluded. Symlinks are rejected. Large repositories should select
a content subdirectory or configure a scoped publication. The quick RDF reference
documents every named typed subject; to bound it, set `--max-subjects` or
`ga:maxReferenceSubjects` on a [site overlay](site-overlays.md), and the
subjects beyond the bound are reported as one quality issue that counts them.
A file or subject too large for one page is published in part, as described in
[Large RDF files](build-policy.md#large-rdf-files).
The RDF files may declare at most 1024 distinct prefix bindings, each counted
once however many files repeat it; `--max-prefixes` or `ga:maxSourcePrefixes`
changes that limit.

When the selected directory is an unconfigured Cargo package or workspace
root, a quick build also publishes **Rust source** under `reference/rust-source/`. It
reads conventional library and main binary roots, explicit manifest targets,
and modules declared from those roots. The exported graph retains file
digests, source locations, module relationships, public declarations, and
authored doc comments. The overview shows a bounded selection and adds a
commit-qualified link when the observed bytes match that Git commit.

This collection reads syntax. It does not run Cargo, build scripts, or macros
or resolve the effective API after feature selection and re-exports. It
collects module-level public declarations. A
declared module whose external source is unavailable is recorded with its
location and coverage status.

If collected RDF explicitly declares EKGF Data Elements or contains
unresolved manifestation sightings, the website's **Data** section includes
**Data Elements** at `/data/elements/`. The inventory links to a page per data element,
such as `/data-element/product-category/`, with its asserted label or preferred
business term, IRI, identifiers, available definition, manifestations, and
sightings, and with the use cases and stories that use it. In the website's PDF
the inventory gives the same evidence of every concept, unless it has more than
1 MiB of text. The pages join assertions across
the selected RDF contributions and render from the retained graph.
**Unresolved sightings** lists explicitly typed manifestation occurrences with
no asserted link to an identified data element. The inventory includes these
observations even when no concepts have been identified.

A sighting lists the artifacts, statement roles, and source coordinates the
RDF declares. A recognized source repository, full commit, relative file
path, and identified artifact can supply a commit-qualified file link.
GraphArch preserves declared coordinates because the source vocabulary does
not specify their indexing convention. The website does not infer concepts
or sightings from matching field names.

For an existing MkDocs repository, the same command reads `mkdocs.yml` or
`mkdocs.yaml` and translates supported metadata, navigation, and content settings.
See [Import MkDocs sites](mkdocs.md) for supported constructs, explicit diagnostics,
and the distinction between content import and theme reproduction.

For a Docusaurus repository, `grapharch build` recognizes a root
`docusaurus.config` file with a `.js`, `.mjs`, `.cjs`, `.ts`, `.mts` or
`.cts` extension. It imports Markdown and local images from the
conventional `docs/` directory and derives navigation from the files.
The import does not evaluate JavaScript or TypeScript configuration, so it
does not apply custom docs paths, sidebar scripts, plugins or slug overrides.
[MDX pages](../collectors/markdown-files.md#mdx-pages) are published without
running their components.

Repository Markdown and Docusaurus use GitHub-style heading anchors.
For example, `Gap 3 — Café` becomes `#gap-3--café`. Each space contributes
a hyphen, and repeated headings receive numbered suffixes. Imported MkDocs
sites keep GraphArch's existing collapsed anchors.

`.grapharch/grapharch.ttl` is read as configuration, and so is a
`grapharch.ttl` or `project.ttl` in the source directory or a
any other RDF file in `.grapharch/`. A `ga:Project` without targets refines this
generated website: its title, address, theme, site registry, exclusions and
disabled renderers; see
[Refine a zero-configuration site](site-overlays.md). If the project declares
targets, they are published instead, all of them into one output;
see [Build every target](publication-families.md#build-every-target). Invalid
configuration remains an error.

## Publish your project

Choose the guide for the publication you want:

| Publication | Guide |
| --- | --- |
| Related ontologies with linked vocabulary chapters | [Ontology families](ontology-families.md) |
| A standards-style specification and PDF | [Specification renderer](specification-renderer.md) |
| A documentation website of guides and topics | [Self-hosted documentation](self-hosting.md) |
| Separate specification, companion website, and PDF | [Publication families](publication-families.md) |

For an ontology family, define your project and its targets in
`.grapharch/grapharch.ttl`, then build the repository checkout:

```sh
grapharch build
```

This publishes every target. The
[ontology-family guide](ontology-families.md) explains membership, namespace
hints, remote repositories, and the generated files. Source files stay in your
project; generated files go to `.grapharch/output`, or to the directory you give
with `--output`.

Use the same GraphArch version and command in CI. Publish the
generated files to GitHub Pages or another static host. Browse the
[showcase gallery](../showcases.md) for working output before choosing your
publication style.

