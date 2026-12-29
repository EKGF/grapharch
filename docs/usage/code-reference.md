---
title: Code reference
parent: Usage
grapharch:
  subject: urn:grapharch:docs:usage:code-reference
---
# Code reference

When a repository build collects Rust or Python code, the website adds the
**Code** section to its primary navigation (see
[Chapters](chapters.md)). Its landing page at `/code/` counts and
links each section: **Deliverables** (see below), then **Modules**.
**Code → Modules** shows the complete module tree.
The sidebar’s **Modules** heading links to the overview, with package and module
roots directly beneath it in a collapsible tree; module pages list their child
modules and declarations, grouped by kind. Every declaration has its own page,
unless there are more of them than the reference has pages (see
[Large repositories](#large-repositories)).
Language labels appear only when collected code spans multiple languages.
Canonical URLs always retain their language namespace.
Authored guides remain in Documentation. Repository retains project facts.
No Code tab is emitted for a publication without selected code-reference pages.

The document stage creates these pages from collected observations. The resolved
publication plan retains their routes and hierarchy. Rendering and search use
that pinned graph, including after export/import and removal of the source tree.
The same behavior applies to repository builds and configured website builds.

## Deliverables

**Code → Deliverables** lists everything the repository publishes, one page per
deliverable, grouped by kind. Each is recorded in the documentation knowledge
graph as a `ga:Deliverable` (see `crates/grapharch-core/ontology/code.ttl`) with its name,
kind, registry and registry page, version, SPDX licence, the code package and
source modules it is built from, and the evidence it was found in. Deliverables
are derived statically; nothing in the repository is built or run.

| Kind | Found from |
| --- | --- |
| Crate, npm package, Python distribution, Go module | A root or workspace manifest that allows publishing (`publish = false`, `"private": true`, and `tool.uv.package = false` exclude a package), or a manifest in the directory a workflow publish step runs in |
| Binary | Cargo binary targets whose source file exists, `package.json` `bin` commands, `[project.scripts]` console scripts |
| Container image | `docker/build-push-action` with `push` (tags from the step or a `docker/metadata-action` step), `docker push`, `docker buildx build --push`; a Dockerfile that no workflow pushes is listed without a registry |
| Maven artefact | `pom.xml` and the `<modules>` it lists; packaging `pom` is not an artefact |
| Release asset | Files attached by `softprops/action-gh-release`, `ncipollo/release-action`, `svenstaro/upload-release-action` or `gh release create/upload` |

Workflow publish steps (`cargo publish`, `npm`/`pnpm`/`yarn publish`,
`pypa/gh-action-pypi-publish`, `twine upload`, `uv publish`, `mvn deploy`,
`gradle publish` and others) add their job and step as evidence. A
`${{ … }}` expression is resolved only from the repository path and literal
`env` values; an image or asset whose name stays unresolved, such as one built
from a secret, is not recorded. A workflow or POM that cannot be parsed becomes
a `repository-deliverable-source-invalid` warning on the software project.

Deliverable URLs are `/code/deliverables/<kind>/<name>/`, with kind one of
`crates`, `npm`, `python`, `go`, `maven`, `binaries`, `images` or
`release-assets`, and the name escaped like other code URLs.

## Canonical URLs

Rust routes include the Cargo package, target kind, qualified name and item kind:

- `/code/` — the Code chapter landing page.
- `/code/deliverables/` — the deliverables overview.
- `/code/modules/` — the module overview.
- `/code/rust/catalog/library/modules/catalog/parser/` — a Rust module.
- `/code/rust/catalog/library/struct/catalog/parser/Token/` — a Rust structure.
- `/code/python/modules/scraper/cli/` — a Python module.
- `/code/python/modules/scraper/cli/class/Crawler/` — a Python class.
- `/code/python/modules/scraper/cli/property~20getter/Crawler/value/` — a property getter.
- `/code/python/modules/scraper/cli/property~20setter/Crawler/value/` — its setter.
- `/code/python/modules/scraper/cli/property~20deleter/Crawler/value/` — its deleter.

Routes do not contain source line numbers, source content hashes or internal
observation IDs. Moving a Rust module to another file using `#[path]` preserves
its route. Python qualified names are collected using the repository root or
conventional `src/` source root, with `__init__.py` representing its package.
Moving between those two layouts preserves a module's route. Renaming a package,
module or declaration changes its public identity and route.

Letters, digits, hyphens, underscores and periods retain their spelling. Other
UTF-8 bytes use reversible `~hh` escapes; the escape character is escaped too.
Case is preserved. Library and binary target namespaces are distinct even when
they share a name. When several declarations have the same canonical URL, the
first one is documented and a `code-reference-ambiguous` issue names the others;
none gets an unstable numeric suffix.

Python code declares some functions in parts. These parts are variants of one
function, not repeated declarations. The page of the function lists their
signatures and lines:

- Each `@overload` belongs to the implementation. In a protocol or another class
  without one, the first overload stands for the method.
- A function `_` that `@area.register` registers belongs to `area`. A
  registration with a name of its own also has a page of its own.
- A getter that `@value.getter` declares after `@property` replaces the first one
  and belongs to it. A setter and a deleter have their own pages.

A function or class that an `if` or `try` statement declares has a page too. The
page says under which condition, as the source writes it. When several branches
declare the same name, they share one page, which lists each alternative with its
condition. A declaration outside the branches comes first. The alternatives of a
class also share the pages of their methods. A name that is declared twice within
one branch is still reported.

What `if TYPE_CHECKING:` declares is marked "for type checkers only", and is left
out when the program declares the same name. Declarations under
`if __name__ == "__main__":` and inside functions have no page.

## Current coverage

Rust collection follows declared modules, including inline modules and external
module files. It records public declarations, documentation, signatures and
source evidence without compiling the repository or running macros. Conditional
compilation, expansion, trait implementation selection and compiler name
resolution remain outside this collector's coverage.

Rustdoc item links in crate Markdown and source comments resolve to selected
Code pages using collected crate/module scopes, imports, aliases and re-exports.
Shortcut, reference-label and inline forms retain their labels. `crate`, `self`,
`super`, `Self`, kind disambiguators and function suffixes are supported.
Public inherent methods/constants of observed types and trait members have
canonical pages. An inherent implementation may live in another source module;
its URL follows the owning type, while its comments retain the implementation's
lexical scope. Declarations that share the page of their module keep their own
scope too, and links to them lead to their section of that page. The comment of a
module sees the names of the module when it starts with `//!`, and those around
the module when it starts with `///`, as in rustdoc. Declarations of one name,
written for different configurations, count as one item.

A name that is not in scope is an `unresolved-reference` error only when nothing
has the name. Otherwise it is an `item-not-in-scope` warning, which says what to
write so that rustdoc resolves the link too:

- When exactly one item of the crate, or else of the repository, can be meant,
  the link leads to it.
- When there are several, the label is shown as text and the warning names them.
  The same holds for a type and a function of one name, which rustdoc tells apart
  only by a prefix such as `enum@`.

The same link in several places of one page is one issue, with their number.

Some links name an item that exists but has no page: one that is not public, a
macro or what the text of a macro call declares, a name in a module that includes
generated code, or a member of a trait implementation. Their label is shown as text too, with an
`undocumented-item-reference` finding of severity `info`, which fails no build. The names of private items are
not published otherwise: only those that a source comment links to are recorded.

An item of the standard library or of a dependency is linked to its documentation
at doc.rust-lang.org or docs.rs, for the version that `Cargo.lock` names. GraphArch
downloads nothing for this. The path does not tell the exact address of the item,
so the link is a search in that documentation that opens the first result. The
label stays text, with the same finding, when the version is not known, when the
dependency is not from crates.io, or when only a glob import can bring the name.

In a Markdown page, brackets without an address, such as `[Name]`, are a link
only if the name is that of an item; otherwise they stay ordinary text, as
CommonMark reads them. The address in `[text](name)` is first that of a page, for
which the extension `.md` or `.mdx` may be left out, and then a name. An address
with `::` is always a name, and is reported when no item has it. A file that a
crate includes with `#![doc = include_str!("…")]` is read as Rust documentation
instead, so there `[`Name`]` is reported too when nothing has the name.

Other source-comment content remains inert. This is lexical resolution, without
compiler expansion, dependency API downloads, trait implementation selection or
executable doctests. Verified source links
identify the observed Git revision; changed local files retain a location without
claiming to match that revision.

Python collection parses declarations without executing source. Its hierarchy
uses the collected module names and package directories. Custom import roots,
runtime import hooks and generated modules require additional collector support.
Python signatures and documentation comments are not yet collected.

The collector recognizes class accessor decorators `@property`,
`@builtins.property`, and attribute decorators ending in `.getter`, `.setter`
or `.deleter`. Their roles distinguish declarations with the same qualified
name, without adding source positions to URLs. This is a syntactic observation;
decorator aliases and runtime rebinding are not resolved. Repeated declarations
with the same name and role remain ambiguous: the first is documented and the
others are reported.

Additional language collectors can contribute their own native module
or package hierarchy; languages without such a hierarchy can use source
directories. This release collects Rust and Python only.

## Files that cannot be read

A Rust file that cannot be parsed, is not UTF-8, is larger than 2 MiB, is
reached through a symbolic link or outside the checkout, or belongs to a module
that has two source files, costs only itself. Its module says “source
unavailable”, and a `code-source-unreadable` issue names the file and the cause.
`--strict` and `--fail-fast` fail the build.

## Large repositories

The code reference has at most 8,192 pages, of which 2,048 are kept for
deliverables and HTTP APIs. A repository with more modules and declarations than
that gets fewer, longer pages:

1. Declarations are documented on the page of their module, each with its
   signature, comment and source.
2. If the modules alone are too many, the most deeply nested ones are documented
   on the page of the module around them.

Links to a declaration then lead to the page that documents it. A
`code-reference-condensed` issue says that this happened.

A page holds 200 KiB of Markdown. When its declarations need more, the later
ones are listed by name, and what still does not fit is counted on the page and
in a `code-page-too-large` issue.

GraphArch reads at most 65,536 Rust files, 458,752 Rust declarations and
imports, and documents 131,072 items with 256 MiB of names, signatures and
comments. Beyond these limits the reference holds what was read before the limit,
and a `code-reference-incomplete` error names the first item left out.
