---
title: Local preview
parent: Usage
nav_order: 2
permalink: /usage/local-preview/
grapharch:
  subject: urn:grapharch:docs:topic:usage:local-preview
---

# Preview a website while you write

`grapharch serve` builds the website that `grapharch build` generates, serves
it on your computer, rebuilds it when a source changes, and reloads the open
pages:

```sh
grapharch serve
grapharch serve ./my-project --open
grapharch serve ./ontology.ttl --port 9000
```

It prints what it builds, where the files go and the address,
`http://127.0.0.1:8770/` unless you choose another port, and runs until you
press Ctrl-C:

```text
Building /work/my-project
Output: .grapharch/output
Serving http://127.0.0.1:8770/ and rebuilding on every change. Press Ctrl-C to stop.
Built in 4.2 s: .grapharch/output/site/index.html
```

You can open the address at once. It shows the website that the last run left
while the first build runs, or says that the website is being built.

| Option | Effect |
| --- | --- |
| `--port 9000` | Listen on another port; `0` takes any free one |
| `--open` | Open the website in the default browser |
| `--output preview` | Write to another directory, which must be new, empty or the output of an earlier preview |
| `--no-watch` | Build once, without rebuilding on changes |

The options of `grapharch build` that shape the website, such as `--offline`,
`--site-url` and `--fail-fast`, work here too. The source must be one that
`grapharch build` accepts.

A project that declares several publication targets is previewed whole: every
target has the address it has in the output of `grapharch build`, so links
between a website and its specification work. With `--target` the preview shows
one of them. See
[Build every target](publication-families.md#build-every-target).

## When a rebuild happens

Any change to a file beneath the source directory starts a rebuild, except in
files that `.gitignore`, `.ignore` or `.grapharchignore` exclude and in the
output directory. A change to the configuration in `.grapharch/` starts one too,
and so does a switch to a branch with another
[edition](publication-families.md#how-a-build-finds-its-edition).
Edits made
close together count as one. Every rebuild collects and renders the whole
website, so a large project takes as long as `grapharch build` does without its
PDFs.

For a single source file, only that file is watched.

While a rebuild runs, the previous website stays available. If a build fails,
the open pages show the error and keep the last good version; the next change
tries again. If the first build fails there is no website yet: the page then
says that the build failed, shows the error, and opens the website once a change
makes the build succeed. With `--no-watch`, a failed build ends the command with
an error, which a page opened during the build shows.

When a change breaks one of several targets, the last version that had it stays
too. A target that could not be built from the start is reported in the terminal,
and the others are shown.

## PDFs

A preview does not compile the PDFs of the website on every change. Opening a
PDF link builds them for the current version, so the first one takes as long as
a complete build. Until then the output directory has a small stand-in for each
PDF; run `grapharch build` for the files to publish.

## Where the files are

The preview writes to the same [output directory](getting-started.md#where-the-files-go)
as `grapharch build`, `.grapharch/output/` in the source directory. The files
stay there after Ctrl-C.

Each version is built beside the last one and replaces it only when it is
complete. A build that fails or is interrupted leaves the last good website as
it was. The script that reloads pages is added while a page is served, never to
a generated file.

After the first build, the terminal shows only the quality issues that are new or
solved since the last one, and the total. `--verbose` shows each of those in
full. When a report does not list every issue of a kind, the number tells what
changed: `at least 2 issues`.

One process at a time writes to an output directory. A second `grapharch serve`
or `grapharch build` for the same source stops with a message that has the
address of the running preview. Choose another directory with `--output` to run
both.

The server accepts connections from your own computer only. It is a preview,
not a way to host the website; see [static hosting](static-hosting.md).
