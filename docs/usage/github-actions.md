---
title: GitHub Actions
parent: Usage
nav_order: 8
permalink: /usage/github-actions/
grapharch:
  subject: urn:grapharch:docs:topic:usage:github-actions
---

# Build documentation in GitHub Actions

Keep your publication configuration with your ontologies, then use one GraphArch
step to build their specification website, PDF and documentation KG. The action
installs and verifies the latest published GraphArch release on every run.

## Build in one step

Use the moving `latest` action so action fixes and generator upgrades reach your
repository without a source commit. After checking out your repository, add:

```yaml
- uses: actions/checkout@v7
- uses: EKGF/grapharch/.github/actions/grapharch@latest
  id: docs
  with:
    source-kind: checkout
    source: .
    output: build/docs
```

The one-step build examples use `EKGF/grapharch/.github/actions/grapharch@latest`.
To build and publish to GitHub Pages in one step, use
[`EKGF/grapharch-ghpages@v0`](https://github.com/EKGF/grapharch-ghpages#readme),
listed on the
[GitHub Marketplace](https://github.com/marketplace/actions/grapharch-ghpages).

Every run resolves the latest published, non-draft, non-prerelease release and
its exact tag commit independently of the action checkout. The installer verifies
the archive checksum, version, platform and source provenance, including on cache
hits. Release selection happens before looking up the versioned binary cache.
An API, metadata or verification failure stops the run; an older cached release
or the action's own Cargo version is never substituted.

GraphArch discovers a unique project and target from publication hints in your
repository’s RDF. Put those hints in your ontologies or a separate RDF file
alongside them. Ambiguous or incomplete hints fail explicitly. To use external
definitions instead, supply `definitions`, `project` and `target` together.

`source-kind: checkout` records provenance from a local Git
checkout. Use `directory` to collect a plain source directory; GraphArch never
switches between these modes implicitly. Paths with spaces are supported. Keep
generated output directories ignored in your repository when also building
locally.

The step exposes `publication-path`, `pdf-path` and `kg-path` as absolute paths.
The publication path is the website directory containing `index.html`. Use
these outputs to upload artifacts or integrate your own deployment process.
The KG archive is exposed separately. `pdf-path` is empty for paginated or bookshelf publications without a single collection PDF; book PDFs remain inside the publication directory. A failed build fails the step.

To run [`grapharch build`](getting-started.md), set `mode: build`. It takes only
`source`, `output` and, to publish one target, `target`: everything else comes
from the repository. It exposes the same three paths. `publication-path` is the
website, or the only specification of a build without a website, and `pdf-path`
is that publication's own PDF.

For installation alone, set `mode: install`; the `grapharch` command is then
available to subsequent steps. Give its `build` an `--output` directory without a
leading dot, because `actions/upload-artifact` skips hidden directories such as
the default `.grapharch/output/`:

```yaml
- uses: EKGF/grapharch/.github/actions/grapharch@latest
  id: grapharch
  with:
    mode: install
```

Every mode exposes `version`, `revision` and `binary-path`. `revision` is the
verified release source commit. Deployment is a separate choice.

### The address of the website

With `mode: build` or `mode: install`, the action finds the
[public address](project-websites.md#the-public-address) of the repository's
website. It sets `GRAPHARCH_SITE_URL` for its own build and for the steps that
follow. The website then gets its social cards, canonical links and sitemap, also
from a build with `--offline`.

A job that builds several websites must state the address of each: this one
address is that of the whole GitHub Pages site. Give each `grapharch build` its
own `--site-url`. For `mode: build`, declare the address in the sources, or set
`GRAPHARCH_SITE_URL` in the `env` of each step.

For a private repository on GitHub Pages, give the job that builds the website
the permission to read the address:

```yaml
permissions:
  contents: read
  pages: read
```

For a website on another host, state the address yourself with `--site-url`, or
set `GRAPHARCH_SITE_URL` for the whole job. The action then leaves it alone.

### The GitHub token of the build

With a GitHub token, the website gets the
[menu of repository families](project-websites.md#repository-families), and
GitHub answers more requests. For a public repository, the action gives its build
the token of the workflow run, `github.token`. You need no extra permissions:
`contents: read` is enough.

- **Another token:** a `GITHUB_TOKEN` in the `env` of the step, the job or the
  workflow comes first. An empty one gives the build no token.
- **Private and internal repositories:** the action does not give its token to
  the build, also when it does not know the visibility. The website can be public,
  and would then show the description, topics, latest release and contributors of
  the repository. The log says that the menu is missing. For the menu, set the
  token yourself:

  ```yaml
  - uses: EKGF/grapharch/.github/actions/grapharch@latest
    env:
      GITHUB_TOKEN: ${{ github.token }}
    with:
      mode: build
  ```

- **Without a token:** the build still works, without the menu.

The website of a public repository names only public repositories, whatever the
token can read.

**Take care with a token that can read more repositories.** A public website of a
private repository then names internal repositories, and the private ones that its
project names with `ga:listedRepository`. See
[What a website may name](project-websites.md#what-a-website-may-name).

With `mode: install`, set `GITHUB_TOKEN` on the steps that run `grapharch`
yourself.

## Regenerate unchanged repositories

The action implementation and published binary advance independently. The
`latest` branch follows GraphArch’s default branch, and the action selects the
latest completed binary release. It does not require the action commit itself to have been released.
There are no public `version` or `expected-revision` inputs. Outputs `version`
and `revision` record the exact generator used for each build.

Add scheduled and manual triggers to the consumer workflow:

```yaml
on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:
  schedule:
    - cron: '23 4 * * 2'
```

The repository Pages workflow permits verified scheduled and manual default-branch
runs to publish, as well as pushes. Pull requests cannot deploy. Keep the moving
`latest` reference for both the reusable workflow and the action. Each weekly run
resolves the newest published stable generator. The documented source
remains the checkout revision selected for the run.

## Install an unreleased source revision

On Linux runners, the same action can build an exact reviewed source revision.
Check out GraphArch separately, then invoke that local action with
`source-revision`:

```yaml
- uses: actions/checkout@v7
  with:
    repository: EKGF/grapharch
    ref: ${{ steps.configuration.outputs.generator-revision }}
    path: .grapharch-tool
    persist-credentials: false
- uses: ./.grapharch-tool
  id: grapharch
  with:
    mode: install
    source-revision: ${{ steps.configuration.outputs.generator-revision }}
```

The configuration output must contain the full 40-character Git commit SHA.
The action verifies that its checkout matches and has no modified or extra
executable inputs, installs Linux compiler dependencies and the repository's
pinned Rust toolchain, then builds with `cargo build --locked --release`.
The runner must provide Git, rustup, and sudo access to apt-get, as standard
GitHub-hosted Ubuntu runners do. Source builds are not supported on macOS or
Windows yet; release installation remains available there.

`binary-path` and `version` retain their existing meanings; `revision` records
the exact source commit. Source builds use a separate runner-temporary build
directory and do not use the release binary cache. `source-revision` explicitly tests an unreleased local action checkout; an
invalid selector or failed build fails the action. Every selection supports `mode: install` and the normal family build
mode.

## Build a Pages artifact

The reusable workflow checks out your repository, builds the family, and stages
the generated website with a downloadable `documentation.nq`. It uploads a
Pages artifact without deploying by default. Start with a manual workflow:

```yaml
name: Documentation
on:
  workflow_dispatch:
permissions:
  contents: read
  pages: write
  id-token: write
jobs:
  documentation:
    uses: EKGF/grapharch/.github/workflows/publish-family-pages.yml@main
    with:
      source-kind: checkout
      source: .
      deploy: false
```

The moving reusable workflow installs the latest verified GraphArch release. The workflow reads the
publication paths returned by the build; it does not recollect sources to
assemble the deployment artifact.

After inspecting the artifact, enable GitHub Pages with **GitHub Actions** as
the publishing source and set `deploy: true`. The deployment uses the
`github-pages` environment and returns a `page-url` workflow output. Set
`include-kg: false` to omit the downloadable KG. You can add branch triggers
when you are ready for automatic publication.

## Build a repository documentation website

Call the repository workflow to build documentation from the commit that
triggered the run. GraphArch discovers its supported source formats at the
selected path. Set `source` to a specific documentation directory or file
when the repository root is outside the intended documentation scope.

```yaml
name: Repository documentation
on: [push, pull_request, workflow_dispatch]
permissions:
  contents: read
jobs:
  documentation:
    uses: EKGF/grapharch/.github/workflows/publish-repository-pages.yml@main
    with:
      source: .
```

Keep the `main` reference so scheduled builds receive action fixes and generator
upgrades without consumer commits. The generated website is
available in the `grapharch-website` Actions artifact. Its
`grapharch-build.json` records the repository, scanned commit, source path,
and verified generator version and revision. The retained administrative
graph is outside the uploaded site directory.

To use this workflow as the Pages publisher for a repository, select
**GitHub Actions** as the Pages source, set `deploy: true`, and grant
`pages: write` and `id-token: write` in addition to `contents: read` on the
calling job. The workflow deploys only push, scheduled and manual runs on the
current default branch. Pull requests retain Actions artifacts.

A private or internal repository needs GitHub Enterprise Cloud and a Pages site
whose visibility is **Private**. The workflow stops when that site is public,
and after each deployment it checks that the site asks for a GitHub login. Only
people who can read the repository can open the website.

Keep existing site publishers in place and use artifact-only mode when
adding a separate GraphArch build for documentation coverage.

### Link the published site from the README

Whenever a repository publishes GraphArch documentation, add a **GraphArch**
badge near the top of its root README. Use the public documentation URL as the
badge destination. For a GitHub Pages project site, replace `OWNER` and
`REPOSITORY` in this example or use the configured custom domain.

```markdown
[![GraphArch](https://img.shields.io/badge/GraphArch-2563eb)](https://OWNER.github.io/REPOSITORY/)
```

Keep the badge label as `GraphArch` so readers can find the published docs
across repositories.

## Check live showcases in CI

GraphArch’s own gallery is also an integration test suite. In a clone of the
GraphArch repository, run every declared showcase and retain evidence when an
upstream repository changes:

```sh
cargo nextest run --test documentation --run-ignored only -E 'test(live_showcases::)'
```

The test writes to `output/showcase-verification`, which must be new or empty.
It checks every case with bounded parallelism, records unexpected failures as KG
diagnostics, and fails if any case fails. It retains `report.json`, `verification.nq`, and each available
case’s artifacts and KG. A collection failure may prevent a case KG from being
available; the report says so explicitly. Repository failures include the observed
commit and source location. A case also fails when a relative `href` or `src` in
its published HTML does not name a file that the same case publishes, such as a
PDF edition that was not built. Absolute links are not fetched.

The GraphArch website workflow runs these live checks on changes and nightly.
It uploads the evidence even when verification fails and blocks publication of
an incomplete gallery. Pinned offline fixtures remain separate regression tests;
they are never substituted for an unavailable live source.

## Authored PlantUML rendering dependency

The action explicitly installs Temurin Java 21 and PlantUML MIT 1.2026.9 during
setup, including `mode: install`. The official release JAR is pinned by SHA-256
in `packaging/setup_plantuml.py`; cached bytes are rechecked before use. Setup
verifies the reported version and renders a small Smetana class diagram before
adding the launcher to PATH. Unsupported platforms, checksum mismatches and
missing Java fail setup.

Automatic OWL class diagrams use the native Rust SVG renderer and need none
of these tools. Authored PlantUML diagrams require Java and the local launcher;
those that explicitly use other layout engines may have additional
prerequisites. The CLI does not send diagram content to an external service.
Rendering an already collected and documented KG requires neither Java nor
PlantUML.

Repository CI uses `.github/actions/setup-plantuml`, which calls the same
installer. Direct CLI users rendering authored PlantUML must install Java and PlantUML on PATH themselves.
The JAR is an explicit CI tool dependency, not bundled into GraphArch binaries.

### Runners without fontconfig, fonts or Temurin downloads

Java draws text through fontconfig on Linux. On a runner without fontconfig or
without installed fonts, such as a minimal self-hosted container without root,
PlantUML stops with `Fontconfig head is null`. When `fc-list` is absent or
lists no fonts, setup maps Java's logical fonts to the Liberation Sans, Serif
and Mono files that GraphArch already bundles for its PDFs. It copies them into
the tool cache next to the launcher, writes a `fontconfig.properties` there and
starts Java with `-Dsun.awt.fontconfig` pointing to it. No package, root
access or font download is needed, and the Java installation is not modified.
Liberation Sans is metric-compatible with Arial, which the layout engine
measures. A runner with working fontconfig keeps its system fonts.

`actions/setup-java` downloads Temurin from the Adoptium service. When a runner
cannot reach it, supply a preinstalled Java runtime instead; setup then skips
the download and uses that runtime for the probe and for every diagram:

```yaml
- uses: EKGF/grapharch/.github/actions/grapharch@latest
  with:
    java-home: /opt/java/temurin-21-jre
```

The value must be an absolute path whose `bin/java` exists. Outside the action,
`python3 packaging/setup_plantuml.py` reads the same runtime from
`GRAPHARCH_JAVA_HOME`, falling back to `JAVA_HOME`, and needs the
`RUNNER_TOOL_CACHE` and `GITHUB_PATH` variables that every Actions runner sets.
The PlantUML JAR itself is still downloaded from its GitHub release and
checked against the pinned SHA-256.

OWL class neighborhood diagrams need neither Java nor PlantUML: GraphArch draws
them with the native Rust renderer (see
[OWL class diagrams](../features/owl-class-diagrams.md)). Java and PlantUML are
only for [authored PlantUML diagrams](../collectors/plantuml.md). A build without
authored PlantUML sources can set `uml-renderer: 'false'` to skip their setup;
`java-home` then must stay unset.
