# Agent instructions

These instructions apply throughout this repository. Read more specific
instructions in a directory before changing files there.

## Working rules

- No compliments. Communicate plainly and report evidence and limitations.
- Find root causes. Do not substitute symptom fixes or workarounds.
- Breaking changes are welcome when they improve the design. Do not retain
  compatibility layers merely to avoid a breaking change.
- Fail fast on invalid input, unsupported behavior, and violated invariants.
  Return explicit errors; do not silently skip data, invent content, or add
  fallback behavior. Honor explicitly configured diagnostic collection modes.
- For a bug, write a regression test first, demonstrate its failure, then fix
  the implementation until the test passes.
- Preserve unrelated working-tree changes. Other contributors may be editing
  this repository or sibling repositories concurrently.

## Git workflow

- Attempt a commit as soon as an authorized, reviewable slice is ready and you
  reasonably expect its lints and tests to pass. Do not hold changes uncommitted
  while pre-running checks that the installed commit hooks already enforce.
- Inspect the installed hooks and let a normal commit run their checks. Never
  bypass hooks. If a hook fails, fix the root cause and retry the commit promptly.
- Run relevant regression tests and any required checks not covered by hooks.
  Establish a failing regression before fixing a bug; broader validation can run
  after the commit. Commit any resulting repair promptly.
- Commit only the current task's files. Preserve unrelated edits and check the
  index before staging so another contributor's staged changes are not included.
- Work on a non-default branch. Never push directly to the default branch.
- For each reviewable slice, push its branch and create a pull request as ready
  for review. Do this without asking for additional commit, push, or PR approval
  when the implementation is already authorized. Use a separate branch and PR
  for the next independent slice.
- Repository commits, branch pushes, and PRs do not authorize unrelated changes,
  a package release, or deployment. Honor the task's release and deployment scope.

## Architecture

Read [the architecture](docs/other/architecture/README.md) and
[the deliverables](docs/other/architecture/deliverables.md) before structural
changes. Treat architectural decision records as authoritative if present;
surface conflicts instead of silently disregarding them.

- Distribute one CLI, with specialized collectors, documentors, and renderers
  behind explicit interfaces.
- Keep each collector small and focused on one kind of documentable input.
  Collectors interpret source-specific hints and contribute RDF with provenance.
- Run independent collectors concurrently, stream bounded output through
  channels, and respect each store's writer concurrency constraints.
- Documentors consume collected RDF to generate documentation fragments.
- Renderers consume resolved publication plans pinned to a KG revision. They
  must not reread original sources or derive publication content outside the KG.
- Keep ontology identities distinct from documentation component identities.
- Preserve provenance, stable identities, deterministic ordering, and isolation
  between source contributions. Never replace unrelated graphs.
- Support distinct specification, companion website, and PDF publication targets
  without coupling their presentation or inventing source descriptions.
- Record diagnostics in the KG against the observed source revision. Distinguish
  warnings from failed operations.
- Keep execution bounded. Do not introduce unbounded queues, whole-dataset
  buffering, repeated per-link graph queries, or implicit network import fetching.

## Repository conventions

- The publication stages are workspace crates in `crates/` (one crate per
  stage, support crate or suite); the `grapharch` app crate is the root
  package in `src/`. See the architecture's code layout.
- The documentation ontology and validation shapes live in
  `crates/grapharch-core/ontology/`, compiled into the program.
- Documentation sources live in `docs/`; executable showcases live in
  `examples/`; regression tests live in `tests/<group>/`.
- Showcases also serve as acceptance tests. Verify that rendering works from a
  restored exported KG after removing the original source files.
- Keep copied example sources reproducible. Record their origin, revision or
  working-tree state, license, and content hashes. Never describe uncommitted
  sources as identical to a committed revision.
- Generated artifacts belong under ignored output directories. Fix source files
  and regenerate; do not rely on hand-edited generated output as the solution.
- When setting up published GraphArch documentation for a repository, always
  add a `GraphArch` badge to the root README and link it to the published site.
  Use the [badge template](docs/usage/github-actions.md#link-the-published-site-from-the-readme).
- Do not modify sibling repositories without authorization.
- Every release is a patch bump (`x.y.z` → `x.y.z+1`), including breaking
  changes and new APIs. Never bump the minor or major version.
- All I/O is asynchronous and file I/O goes through `async-fs-io`: see [ADR 0001](docs/decisions/0001-asynchronous-io-through-async-fs-io.md).

## Verification

Every directory of `tests/` with a `main.rs` is one test program; the comment at
the top of its `main.rs` says what belongs there. Put a new test file in one of
them and add it to its `main.rs`. Never put a test file directly in `tests/`:
Cargo would link all of GraphArch for it again.

Run the relevant regression tests and checks for the change, relying on commit
hooks for checks they already enforce rather than running them twice:

```sh
cargo nextest run --test <group> -E 'test(<test_file>::)'
cargo fmt --check
cargo clippy --all-targets -- -D warnings
git diff --check
```

Use `cargo test --all-targets` for changes affecting shared pipeline behavior.
For UI changes, check the generated page in a browser, including keyboard and
responsive behavior. For PDF layout changes, render and visually inspect the
affected pages. Report what was checked and any remaining limitations.

## Shell scripts

Never write `set -e`, `set -eu`, `set -euo pipefail`, or `set -o errexit`.
Check each command's exit status explicitly at its call site with `if`, an
explicit status variable, or a failure handler. Ignore a failure only when it is
genuinely harmless, with a comment explaining why. `set -u` and
`set -o pipefail` on their own are allowed.

The shell disables errexit in several conditional contexts, including functions
called from those contexts. It therefore cannot provide reliable error coverage.
