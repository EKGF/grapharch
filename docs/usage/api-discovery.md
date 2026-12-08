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
resolved with a bounded traversal. External references are never fetched and
fail collection where resolution is required. Component schemas are also
available in **Data → Schemas**.

FastAPI discovery recognises imported `FastAPI` and `APIRouter` constructors,
HTTP method decorators, local `include_router` composition and literal prefixes.
It retains handler signatures, route metadata (including response models and
security/dependency declarations), and observed class declarations. These are
source observations, not executable Pydantic-generated schemas. Imported routers are composed through collected module identities, including
relative imports and aliases in repository-root and src layouts. Missing or
ambiguous imported declarations, dynamic paths/prefixes and unsupported
decorators produce explicit unresolved details (ambiguity fails the build). Unknown prefixes never produce guessed
operation URLs.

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

Collection accepts at most one MiB per API source and 4,096 operations per API.
The existing Code chapter page and metadata budgets also apply. Exceeding a
budget fails explicitly. Exported graphs retain the evidence needed to render
these pages after the original source files have been removed.

FastAPI discovery requires imported framework constructors and unambiguous, single-assignment router bindings. Rebound or shadowed constructor and router names fail explicitly. Annotation-only globals do not create bindings.
