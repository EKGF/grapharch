# Distribution maintenance

GraphArch distributes one CLI through standalone GitHub release ZIPs, platform-specific Python wheels, and npm packages. The executable in each platform wheel is copied byte-for-byte into its ZIP and npm native package. Installation smoke checks run on every supported native runner before release assembly. Linux requires glibc 2.28 or newer; macOS requires 11 or newer on Apple silicon (Intel Macs are not supported); Windows uses the static runtime. Linux and Windows support x64 and ARM64. Other platforms fail explicitly.

GitHub binaries and the `grapharch` crate are published through the existing release workflow. Python remains `grapharch`; npm is `@ekgf/grapharch` with five `@ekgf/grapharch-<platform>-<architecture>` packages. Scoped npm publication requires its own first publication and trusted-publisher grants; existing unscoped releases are immutable and are not reused under the new names.

## Validate a candidate

Run the **Build and distribute** workflow manually with both publishing switches disabled. This builds five platforms, audits runtime dependencies, runs offline installs through Python/npm and the standalone ZIP, and uploads `release-distribution`. Inspect that artifact and workflow results before publishing.

Source verification and native jobs save compiler caches only after success.
GitHub cache entries are immutable: caching a canceled or failed build can leave
a partial entry that later successful builds cannot replace. Remove such an
entry before expecting a complete dependency cache to be saved under that key.

The cache key hashes every installed rustup toolchain. Hosted runner images
preinstall a floating `stable` that GraphArch never uses, so each image update
changed the key and release builds started cold. `packaging/rust_toolchains.py`
therefore removes every toolchain other than the `rust-toolchain.toml` pin
before the cache is restored.

The `publish` switch creates the GitHub release, which carries the `grapharch.rb` Homebrew formula; [EKGF/homebrew-tap](https://github.com/EKGF/homebrew-tap) copies it from the latest release. Before anything is published, every macOS and Linux build machine installs and tests its own archive with Homebrew (`packaging/homebrew_smoke.py`), from a formula written by the same generator: only the download location and the checksums of the other platforms' archives differ from the released formula. A failure stops the release. The separate `publish-packages` switch enables registry publication. A native-only release can therefore be published before registry ownership is ready. Tag pushes build and publish native GitHub artifacts, while registry publishing remains disabled. Only stable `MAJOR.MINOR.PATCH` versions are supported. For a manually reviewed release, bump Cargo.toml and run `python3 packaging/distribute.py sync-version`; the reviewed version and tag must agree. That synchronization command does not push. The automatic main workflow below owns its own atomic version reservation. After a hotfix on an isolated release branch, synchronize only its base version metadata back to main through the same command; do not copy unreleased code into the release branch.

Main CI builds display `PACKAGE (build RUN)`, using the actual compiler workflow's run number. The exact producer attempt remains in structured provenance, HTML metadata, CLI details and the attempt-specific run URL. The full source revision, workflow and run URL remain in CLI details, the documentation tooltip and HTML/PDF provenance. The badge, credit, PDF and CLI `--version` share this compile-time identity; `-V` remains the canonical package SemVer for installation checks. Artifact consumers preserve the sealed producer identity even when only their job is retried. A different run or source revision fails validation rather than relabelling an executable.

Only the source-verified compiler job prepares `GRAPHARCH_BUILD_CONTEXT`; the build does not infer identity from ambient consumer CI variables. Linux release containers receive that verified context explicitly. Local checkouts display `PACKAGE (local SOURCE)` with a dirty marker when appropriate. Explicitly pinned source installations display `PACKAGE (source SOURCE)` and clear consumer build context. Archives without Git or reviewed revision display `PACKAGE (source archive)` and invent no CI number. Official release artifacts retain canonical package SemVer and a distinct release channel while also exposing their actual build identity. No release/tag is created by this presentation change or by synchronizing main's version metadata.

Configure GitHub environments `release`, `pypi`, `npm`, and `crates-io` with the intended unattended release permissions. Register the PyPI and npm trusted publishers for the **calling workflow**, `automatic-release.yml` for automatic releases, and the matching environment; crates.io uses a token stored in its environment. See the exact setup below. npm publishing requires ownership of the product scope and main package. No sibling checkout is modified by builds.

The registry environments must use custom deployment branch policies allowing
only the `main` branch. Keep them separate from the native `release`
environment: a feature branch or pull request must not obtain registry
publishing identity merely by naming the same workflow file. Owner-approved
manual registry entry points must also run from `main` and receive their own
trusted-publisher registration.

`cargo binstall grapharch` requires the initial crates.io publication so that binstall can discover the manifest. Metadata selects the GitHub ZIP and disables quick-install and compilation strategies. The initial crates.io publication is available; missing supported release artifacts remain hard installation errors. Source crate packaging includes embedded ontology definitions and renderer/font assets, while excluding examples and generated outputs. Archive/package notices include both the default document fonts and bundled Liberation fonts.

## Consumer GitHub Action

Use the shared action to install the latest stable release and build your documentation. Check out the consuming repository first:

```yaml
- uses: actions/checkout@v7
- uses: EKGF/grapharch/.github/actions/grapharch@latest
  id: docs
  with:
    source: .
    output: build/docs
```

`packaging/action_selection.py` resolves the latest stable release and its tag commit. The installer checks the release manifest against that commit. Use `source-revision` to test an unreleased local action checkout.

The default `mode` is `build`. It runs `grapharch build` in the directory `source`, which defaults to `.`, and finds everything else in the repository. Set `target` to the IRI of one target to publish only that one. The output root defaults to `build/docs`. Paths with spaces are supported; all CLI arguments are passed directly without shell interpretation.

Outputs `publication-path`, `pdf-path` and `kg-path` are canonical absolute paths validated to exist beneath the chosen output root. The publication directory contains `index.html`; the KG is checked separately. `pdf-path` is empty when the publication has no PDF of its own, or several. Upload `publication-path` as the website, and optionally include the separate `kg-path` archive in deployment packaging. The action does not deploy or reread sources to assemble outputs.

Use `mode: install` for setup alone, then invoke any CLI command yourself. `cache` defaults to `true`. Outputs `version`, `revision` and the absolute `binary-path` are available in both modes. The verified installation directory is added to PATH. A checksum is fetched and checked even on cache hits. Unsupported platforms, missing artifacts, corrupt archives and version mismatches fail without compilation or alternate downloads. Invalid inputs fail before downloading; CLI failures preserve their exit status. No registry credentials are needed.

## Local UML rendering dependency

The action explicitly installs Temurin Java 21 and PlantUML MIT 1.2026.9 during
setup, including `mode: install`. The official release JAR is pinned by SHA-256
in `packaging/setup_plantuml.py`; cached bytes are rechecked before use. Setup
verifies the reported version and renders a small Smetana class diagram before
adding the launcher to PATH. Unsupported platforms, checksum mismatches and
missing Java fail setup.

OWL diagram generation needs this local renderer. Smetana runs inside Java and
does not require Graphviz. Authored PlantUML diagrams that explicitly use other
layout engines may have additional prerequisites. The CLI does not download a
renderer or send ontology content to an external service. Rendering an already
collected and documented KG requires neither Java nor PlantUML.

Repository CI uses `.github/actions/setup-plantuml`, which calls the same
installer. It uses the Java 21 of GitHub's runner images and downloads Java only
on a runner without it. Direct CLI users must install Java and PlantUML on PATH themselves.
The JAR is an explicit CI tool dependency, not bundled into GraphArch binaries.

## Candidate CI compilation

`Rust CI` is the single automatic candidate workflow. Source changes retain
Linux, macOS and Windows checks. Documentation-only changes use the Linux
self-documentation suites; changes to embedded ontology definitions still run
all three operating systems. The existing manual Docs and SPARQL workflows,
and the nightly Docs schedule, call explicit scopes of this same workflow.

The Linux producer builds the candidate CLI and required test harnesses once,
then uses pinned nextest 0.9.151 to transport that compiled graph. Linux source
tests and documentation tests/site generation run in parallel from that archive.
The documentation suites are partitioned out of the other Linux test job, so their runtime is not duplicated. Rustdoc tests remain
a separate producer check. Consumers verify the producing run, source commit,
workspace, operating system/architecture, compiler, profile, features, input
hashes and executable/archive checksums before running anything. Missing or
mismatched artifacts fail; consumers never compile a replacement or install an
older released GraphArch. An original tiny archive fixture also proves that
compiled tests and their compile-time CLI paths survive deletion/restoration
of the build directory and run with Cargo absent from PATH.

Consumer jobs have read-only repository permissions. The separate Pages job
handles only the generated static site, and deploys only trusted main pushes,
manual runs and schedules. PR and cross-run executable artifacts cannot enter
that privileged deployment path. Archives retain the original workspace path
because existing tests use compile-time source/executable paths; an unexpected
workspace or target location is a hard error.

This does not make debug tests, Clippy analysis, Rustdoc harnesses, and native
optimized release builds interchangeable. Release verification and the five
OS/architecture builds in `distribute.yml` remain distinct configurations.
Each release platform's wheel still supplies the same executable bytes to its
standalone and npm packages. Consumer actions selecting a published `version`
continue to download that verified release without compiling GraphArch;
`source-revision` remains an explicit source-development build.

## Automatic releases from main

The `Automatic release` workflow accepts only a successful **push to main**
whose exact source passed the complete three-OS Rust candidate, Linux source
partition, real SPARQL checks, live showcases, documentation deployment,
package checks, and commit checks. A docs-only dispatch is never release proof.
All main pushes now select that full candidate graph.
The reused compiler job must also have passed the portable release dependency
guard; source proof cannot omit the TLS and unused-PDF-engine checks.

Every release is a **patch** bump, for example `0.2.2` to `0.2.3`, including
breaking changes and new APIs. There is no minor or major increment: a
`GraphArch-Release-Bump:` trailer fails the reservation, and release
verification rejects any version whose patch number is `0`.

Release notes start with a **Breaking changes** section when the release
contains commits marked with `!` or a `BREAKING CHANGE:` (or `BREAKING-CHANGE:`)
footer since the previous version tag, including markers inside squash-merge
bodies. `packaging/release_notes.py` writes that section and GitHub's generated
notes follow it. Each section links the
[migration notes](../docs/usage/migration.md); add an entry there for any
breaking change that needs more than its commit footer to migrate.

A serialized coordinator skips a source superseded before reservation. It
atomically advances main and creates the immutable version tag with a
metadata-only commit. Cargo, its package lock entry, npm, and ontology version
metadata are synchronized. Source/run trailers make the reservation resumable.
The repository token's pushes do not trigger another push workflow, preventing
release loops. A racing main push rejects the atomic reservation. The version commit is created
through GitHub’s signed-commit API; its verified signature, exact parent and
prepared tree are checked before the atomic main/tag update.

The existing distributor checks the exact successful source and verifies that
its release child changed only those version fields. It therefore reuses the
source validation instead of compiling its test suite again. Five optimized
OS/architecture executables still need release builds; each executable feeds
its standalone archive, Python wheel, and npm platform package. There is one
publisher pipeline. The `workflow_run` coordinator prepares the native artifacts
and GitHub release, then dispatches the same workflow with `workflow_dispatch`
for npm. The handoff uses an event that registries support rather than changing
or bypassing its claims. Build and publication have separate serialized
concurrency groups.

PyPI and crates.io get the newest GitHub release once a day, not every release.
PyPI limits the space of a project, and crates.io accepts about one crate a
minute. The schedule of `automatic-release.yml` starts the same workflow with
`registries`; `packaging/daily_registries.py` then chooses the newest GitHub
release and leaves out a registry that has it completely. The run looks at
versions, never at the clock, so the last release of a day is published by the
next run. It has its own concurrency group: no release waits for it. To publish
an urgent fix at once, start it by hand:

```sh
gh workflow run automatic-release.yml --ref main --field registries=true
```

A registry that failed is tried again by the next run, which then publishes the
version that is the newest by that time. The wheels come from the
`release-distribution` artifact of the release run, which GitHub keeps for 30
days.

A retried run keeps the version it reserved, so it could publish after a newer
one. Each publishing job therefore first runs `packaging/superseded.py` and stops
with a clear error: the GitHub release once a newer version is reserved, a
registry once a newer version is released. The newer version contains the same
changes; nothing needs to be retried.

The handoff reuses the original `release-distribution` artifact: it does not
compile GraphArch, repack packages, relabel producer identity, or overwrite
GitHub assets. It requires the same repository/main source, successful source
proof, all five native builds, assembly and original GitHub publication. Every
manifest must match the requested release revision/version, all package checksums
are rechecked, and the public GitHub assets must still match. An absent, expired,
conflicting or incomplete artifact fails explicitly. Homebrew remains a separate
opt-in operation and is not changed automatically. A failed registry fails the
publication run; a successful preparation run alone is not complete publication.

To resume publication from an existing verified assembly, select
`automatic-release.yml` manually with the original successful full source run
as `verified-run` and the original native release producer run as `publish-run`.
For example, replace the two IDs before running:

```sh
gh workflow run automatic-release.yml --ref main \
  --field verified-run='<successful full source run ID>' \
  --field publish-run='<original native release producer run ID>'
```

The existing immutable version reservation is resumed; it is not bumped again.
After authentication or owner configuration is corrected, retry failed jobs in
this publication run rather than rebuilding its native producer.

The action entry point at `.github/actions/grapharch@latest` follows the
`latest` branch. Its workflow advances that branch from `main` without rewriting
history. Each action run independently selects and verifies the newest stable
binary release.

Before the first registry publication, an owner must establish:

- PyPI project `grapharch`: GitHub trusted publisher `EKGF/grapharch`, workflow
  `automatic-release.yml`, environment `pypi`.
- npm package `@ekgf/grapharch` and five organization-scoped native packages `@ekgf/grapharch-linux-x64`,
  `@ekgf/grapharch-linux-arm64`, `@ekgf/grapharch-darwin-arm64`,
  `@ekgf/grapharch-win32-x64`, and `@ekgf/grapharch-win32-arm64`: authenticated package
  ownership and GitHub trusted publishing for `EKGF/grapharch`,
  workflow `automatic-release.yml`, environment `npm`, for every package.
- crates.io: a token that may publish new crates and new versions, as the secret
  `CRATES_IO_TOKEN` of the environment `crates-io` in `EKGF/grapharch`.
- Repository Actions permissions allowing the coordinator to update main and
  tags; protection rules must explicitly permit this trusted release workflow.

No package ownership or trusted publisher is created by these source changes.
The first publication must expose missing ownership/configuration as a hard
error. Never substitute a source-build fallback or report an unpublished
registry channel as available.

Trusted publisher workflow identity follows the calling workflow, not merely the
reusable file containing the upload step. See the official
[npm trusted publishing guide](https://docs.npmjs.com/trusted-publishers/) and
[PyPI reusable-workflow limitation](https://docs.pypi.org/trusted-publishers/troubleshooting/).
Register `release-changelog.yml` separately if registry publication through the
manual release entry point is also required.

GitHub-hosted runners have no configurable queue or acquisition timeout
(`timeout-minutes` limits execution only). When GitHub cannot acquire a runner,
typically macOS arm64, it cancels the job after about 15 minutes with the
annotation "The job was not acquired by Runner of type hosted even after multiple
attempts". The `Retry release runner acquisition` workflow then re-runs the failed
jobs of that `Automatic release` attempt, up to attempt 4, only when every
unsuccessful job is such an unstarted job carrying that annotation. Any job that
started or failed otherwise stops automatic retries. It does the same for
`Rust CI` of a push to `main`, because no release follows without it, but only
while that commit is still the newest on `main`.

Resume a partially published release with GitHub's **re-run failed jobs** action,
so the successful release build artifacts and original producer identity remain
unchanged. npm, PyPI and crates.io retries skip only artifacts whose registry
checksums match the verified local artifact; conflicting bytes fail. Existing
GitHub release assets are also hash-checked and never overwritten. A fresh
rebuild with changed producer identity must not replace an immutable version.

crates.io publishes with a token because trusted publishing cannot create a
crate, and each new workspace crate has to be created by the release that first
contains it. New crates are rate limited; the publisher waits for the time the
registry states.
PyPI can register a pending publisher for a new project. npm ownership
and publisher registration must cover the unscoped CLI and all platform packages.
