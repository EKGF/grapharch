---
title: Compare builds of real repositories
parent: Contribute
grapharch:
  subject: urn:grapharch:docs:topic:other:contribute:baseline
permalink: /other/contribute/baseline/
---

# Compare builds of real repositories

Every green merge is released, and many repositories build with the latest
release. `packaging/baseline.py` shows what a change does to their output
before it is merged: it builds a set of repositories, each at a fixed commit,
with two GraphArch binaries and reports what differs.

It needs Python 3.11, Git, and what GraphArch itself needs to build the
repositories: PlantUML and Graphviz, and for GraphArch's own documentation the
[Typst packages](README.md#testing). Install Poppler to compare
the text and the pages of PDFs. It runs on Linux and macOS.

## Run it

```sh
cargo build --locked --release
python3 packaging/baseline.py run \
  --before path/to/released/grapharch \
  --after target/release/grapharch \
  --work ~/grapharch-baseline
```

The work directory holds the checkouts, both outputs, the log of every
command, and the report: `report.md` to read and `report.json` with every
file, link and issue. The next run reuses the checkouts and replaces the rest.
It must be outside the GraphArch repository, so that results are never
committed.

Add `--only NAME`, once or more, to build some of the repositories. The exit
code is 0 when nothing differs but [computed identifiers](#what-is-not-a-difference),
1 when something does, and 2 when the comparison failed or a repository gave
no output at all.

To compare two directories that are already built:

```sh
python3 packaging/baseline.py compare before/output after/output
```

`--before-grapharch` and `--after-grapharch` name the binaries that built
them, so that their version numbers do not count as a difference.

## What it reports

- Outputs added, removed and changed. Changed files are grouped by their first
  change, so one change in the page footer is one group. For a graph, the
  statements added and removed are counted by predicate.
- Page routes added and removed, and the anchors that a page lost.
- Links within the output that stopped working, that now work, and new ones
  that lead nowhere. Links to other websites are not checked.
- Quality issues added and removed, by severity and kind.
- The exit code of every command, the time of each build and of its stages,
  and the peak memory of its largest process. Times are of one build each: run
  it on an idle machine and repeat it before drawing a conclusion from a small
  difference.

## What is not a difference

The report lists what it replaced, and in how many files:

- the random identifiers of builds and sessions, and of the collection attempts and
  named graphs in a documentation graph;
- the name of the temporary directory in which a specification was built;
- the time at which a remote image was fetched or a repository profile was
  checked;
- the order of the statements in an N-Quads file;
- the version, build, commit and workflow run of GraphArch itself.

GraphArch computes many other identifiers from content, so one changed source
or definition changes them all. The name of a publishing job also depends on
the version of GraphArch. A file that differs only in those is listed
separately, as is a PDF whose text is the same but which differs otherwise.

First compare a binary with itself. Anything it reports is output that
GraphArch does not make the same way twice, or a source outside the
repository that changed.

## Choose the repositories

`packaging/baseline_repositories.toml` is the public set. Give
`--repositories FILE` to use another file instead; repeat it to use several.
**Keep private repositories in a file outside this repository**, and do not
publish a report about them.

```toml
[[repository]]
name = "example"
commands = [["{grapharch}", "build", "--offline", "--output", "{output}", "--", "."]]
[[repository.checkout]]
url = "https://github.com/example/example"
revision = "0123456789abcdef0123456789abcdef01234567"
```

| Key | Meaning |
| --- | --- |
| `commands` | The commands that build it, in order, each a list of arguments. The first that fails ends the build. |
| `commands_before`, `commands_after` | The commands of one side, to compare a repository across a change of command |
| `directory` | Where the commands run (default: the first checkout) |
| `environment` | Variables for the commands |
| `files` | Files to write below `{files}`, by name |
| `checkout` | One or more repositories: `url`, a full commit as `revision`, `path` (default `source`), `branch` (default `main`) and `depth` (default: the whole history) |

Commands and variables may contain `{grapharch}`, `{output}`, `{root}` (the
directory that holds the checkouts) and `{files}`. Both sides build at the
same paths, one after the other, from a cleaned checkout.

Copy the command from the workflow that publishes the site, and the depth of
its checkout: GraphArch reads the history. Prefer `--offline`, because star
counts and rate limits otherwise differ between two builds. GraphArch
0.3.34 and earlier ask GitHub about people even then; set `GITHUB_TOKEN`
when its build fails because of the rate limit.

`ekgf.org` is built with the steps of its Pages workflow. That site must not
change without a decision to change it.
