---
title: API discovery
parent: Usage
grapharch:
  subject: urn:grapharch:docs:usage:api-discovery
---
# API discovery

The **Code → API** section documents HTTP API declarations. Automatic
repository builds and configured website builds collect conventional
`openapi*.json`, `openapi*.yaml`, `swagger*.json` and YAML specifications,
Python source files and Rust source files, respecting source exclusions.
Application code is never imported, compiled or executed.

OpenAPI 3.0/3.1 and Swagger 2.0 operations retain descriptions, operation IDs,
examples, request bodies, responses and authentication declarations. Path-level
parameters and security defaults are inherited; operation parameters override
matching name/location pairs. Local path-item and parameter references are
resolved with a bounded traversal. External references are never fetched: the
path or operation that needs one is left out and reported. Component schemas are also
available in **Data → Schemas**.

FastAPI discovery recognises imported `FastAPI` and `APIRouter` constructors,
HTTP method decorators, local `include_router` composition and literal prefixes.
It retains handler signatures, route metadata (including response models and
security/dependency declarations), and observed class declarations. These are
source observations, not executable Pydantic-generated schemas. Imported routers are composed through collected module identities, including
relative imports and aliases in repository-root and src layouts. Missing or
ambiguous imported declarations, dynamic paths/prefixes and unsupported
decorators produce explicit unresolved details. Unknown prefixes never produce
guessed operation URLs.

Axum discovery recognises imported or qualified `axum::Router::new`, literal
`route` paths, routing-method chains, local bindings, `nest` and `merge` expressions.
Handler signatures are retained when the function is in the same file.
Unresolved router expressions and middleware are reported; middleware does not
establish authentication by inference. Macro expansion, conditional compilation,
interprocedural resolution and runtime router construction are not performed.

An API has a source-and-declaration identity. Each operation has a URL based on
that API identity, HTTP method and exact route template, independent of line
numbers or declaration order. Multiple applications/specifications remain
separate rather than incorrectly merging unrelated services with a shared path.
When a handler already has a uniquely matching Code page, its operation links
to that page. Source and unresolved details remain visible on the API pages and
queryable as graph evidence.

## Incomplete references

An API reference is published as far as it could be read. When a part of it
could not be resolved, the page of the API starts by saying that the reference
is incomplete and lists each part under **Unresolved detail**, the API index
marks its operations, and the [quality report](build-policy.md) names the source
file. A router may have any number of routes, methods and middleware layers in
one chain. These limits apply:

| Limit | Beyond it |
| --- | --- |
| 1 MiB for one source file that declares an API | The file is left out |
| 4,096 operations of one API, 32 MiB of metadata of one file | The operations read so far are listed |
| 64 routers nested in one another | The deeper routers are left out |

A file that cannot be parsed is left out and reported. The existing Code chapter
page and metadata budgets also apply. Exported graphs retain the evidence needed
to render these pages after the original source files have been removed.

FastAPI discovery requires imported framework constructors and unambiguous,
single-assignment router bindings. A router with a rebound or shadowed
constructor or name is left out and reported. Annotation-only globals do not
create bindings.
