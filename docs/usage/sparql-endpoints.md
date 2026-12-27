---
title: SPARQL endpoints
parent: Usage
nav_order: 8
permalink: /usage/sparql-endpoints/
grapharch:
  subject: urn:grapharch:docs:topic:sparql-endpoints
---

# Collect and publish with SPARQL endpoints

GraphArch can collect ontologies, SHACL shapes, and other RDF from an existing
SPARQL endpoint. The endpoint providing source material and the endpoint storing
the documentation KG are independent choices.

## Log in to an endpoint

`grapharch build` and `grapharch serve` can send a login to an endpoint that
your project [configures](../collectors/sparql-endpoints.md#configure-it-in-a-project).
The project's definitions stay as they are: they never contain a login, nor the
name of one.

Set a variable whose name starts with `GRAPHARCH_CREDENTIAL_`. Its value is the
address of the endpoint, followed by the login:

```sh
GRAPHARCH_CREDENTIAL_ONTOLOGY="https://data.example.org/sparql bearer <token>"
GRAPHARCH_CREDENTIAL_CATALOG="https://kg.example.org/sparql basic <user>:<password>"
```

The rest of the name is up to you. GraphArch looks for these variables in two
places:

1. The environment of the build, such as a secret of your CI workflow.
2. The `.env` files in the directory that you build.

If both have a login for the same endpoint, the environment's is used. Two logins
for one endpoint in the same place are an error.

### Keep an encrypted login in the repository

GraphArch reads `.env` files with [dotenvage](https://legra-ai.github.io/dotenvage/),
so a login can be stored encrypted beside your sources:

```sh
dotenvage keygen
dotenvage set --file .env 'GRAPHARCH_CREDENTIAL_ONTOLOGY=https://data.example.org/sparql bearer <token>'
```

dotenvage encrypts the value because the name contains `CREDENTIAL`. On another
computer or in CI, the build needs the same key, for example in the
`DOTENVAGE_AGE_KEY` environment variable.

dotenvage's own rules decide which files count. They include `.env`,
`.env.local`, and files for an environment or a user, and the most specific file
wins. Only the directory that you build is searched. If you run
`grapharch build docs`, put the file in `docs`, not in the directory above it.
`grapharch serve` builds again when one of these files changes.

### What protects a login

- **Only its own endpoint:** a login is sent only when the scheme, host, port and
  path of the configured endpoint equal those in the variable. If a pull request
  changes the endpoint, the login stays behind and the build reports that the new
  address has none. Because the address is encrypted together with the login,
  copying the value to another name changes nothing.
- **No redirects:** GraphArch doesn't follow a redirect. It reports it.
- **HTTPS:** a login for an `http://` address is refused, except on the same
  computer.
- **No other secrets:** GraphArch reads no variable without the prefix.
- **Nothing in the output:** the login appears in no page, graph, manifest, message
  or log, and a page can't include a `.env` file.
- **Your own project only:** showcases of other projects, versions and pull
  request previews get no login.

A login doesn't limit the query. Anyone who can change the query in a trusted
branch can publish whatever the login can read. Use an account that can only read,
and only what you want to publish.

### When a login is missing or wrong

The build goes on without the endpoint and reports why. With `--strict`, it fails.

| Problem | What the message names |
| --- | --- |
| The endpoint asks for a login that you didn't give | The endpoint and the value to write |
| The endpoint refuses the login | The endpoint and the variable |
| The value can't be decrypted or has the wrong form | The variable and its file |

If an endpoint answers without a login while one of your login variables can't be
read, the answer is used and a warning says that it may be incomplete.

Without any of these variables, GraphArch looks for no key and says nothing about
logins.

## Collect RDF from an endpoint

Create a source configuration, for example `ontology-source.yaml`:

```yaml
endpoint: https://data.example.org/sparql
query: |
  CONSTRUCT { ?subject ?predicate ?object }
  WHERE { GRAPH <https://example.org/ontology> { ?subject ?predicate ?object } }
max_source_bytes: 8388608
http:
  timeout_seconds: 30
  authentication:
    kind: bearer
    token_env: ONTOLOGY_API_TOKEN
```

```sh
grapharch publication collect --store output/kg \
  --project urn:example:project --collector urn:example:ontology-source \
  --kind sparql-endpoint --source ontology-source.yaml
```

Each configured collector makes one `CONSTRUCT` or `DESCRIBE` request and owns
one isolated source contribution. Use separate collector identities for distinct
queries against the same endpoint. Optional `default_graphs` and `named_graphs`
set protocol dataset parameters; `source_graph` names the graph for returned
triples. The response must identify its RDF serialization with `Content-Type`.
GraphArch checks response limits, computes its source revision, normalizes blank
nodes, and streams parsed assertions through its bounded graph writer. A bounded
temporary file allows stable revision-scoped blank-node identities without
holding the result graph in memory. Failed requests or malformed RDF do not
replace the last successful contribution and block new assembly.

To publish an ontology family directly from several endpoint queries, place a
list in `family-sources.yaml`, with each item containing `collector` and the
nested `source` configuration above. Run:

```sh
grapharch publication build-family --sparql-sources family-sources.yaml \
  --definitions project.ttl --project urn:example:project \
  --target urn:example:specification --output-root output/family
```

Source queries run concurrently with the configured collection concurrency.
GraphArch does not automatically fetch ontology imports or query other endpoints.
An endpoint query produces an observed result revision; it does not claim that
independent queries all observed the source endpoint at the same instant.

## Store the documentation KG through an endpoint

A writable documentation KG needs stronger guarantees than ordinary SPARQL
Query and Update provide. GraphArch currently accepts an endpoint implementing
RDF4J HTTP transactions with **verified SERIALIZABLE isolation**. A standard
query/update-only endpoint is a collection source, but cannot serve as this KG
backend.

Create `documentation-store.yaml`:

```yaml
query_endpoint: https://kg.example.org/rdf4j-server/repositories/documentation
transactions_endpoint: https://kg.example.org/rdf4j-server/repositories/documentation/transactions
http:
  timeout_seconds: 30
  max_response_bytes: 134217728
  authentication:
    kind: basic
    username_env: GRAPHARCH_KG_USERNAME
    password_env: GRAPHARCH_KG_PASSWORD
```

Use `--sparql-store documentation-store.yaml` instead of `--store output/kg`
for `collect`, `snapshot`, `assemble`, `resolve-scope`, `plan`, `render`, `query`,
`export`, and `import`. `build-family` also accepts either backend; omitting both
selects a fresh temporary in-memory KG. Its ownership manifest retires deleted
inputs belonging to that family build while preserving other contributors and
historical pinned revisions. Failed source discovery blocks promotion.
`grapharch build` uses a fresh in-memory KG.

On opening a remote KG, GraphArch requests serializable transactions and tests
for a phantom/write-skew conflict using two transactions with disjoint inserts
into a fresh probe graph. Both transactions first read the same empty graph;
both commits must not succeed. GraphArch checks that its query endpoint sees the
committed probe and removes that graph after verification. This requires write
permission even for commands that subsequently only read. The check is scoped
to a unique probe graph and never clears existing application graphs.

Contribution promotion, assembly, snapshots, and archive restoration retain
transactional isolation. A pinned revision references immutable contribution
graphs retained in the store; renderers read that revision rather than source
files or changing contribution heads. Exports preserve private control metadata
and named graph contexts, allowing restoration into an empty backend. Treat a
whole-KG export as an administrative archive, not a filtered public RDF download.

Transaction locations must remain within the configured repository's transaction
path and origin. Redirects are rejected. Timeouts, HTTP errors, serialization
conflicts, and response-size violations fail explicitly. GraphArch never retries
an uncertain commit: it stops using that client until the dataset is reopened
and its state inspected. Cancellation rolls back an uncommitted transaction;
a server must also expire abandoned transactions after a process crash.

For these configuration files, credentials come from environment variables and are
never written into source provenance. Endpoint URLs must not contain credentials, query strings, or
fragments. Use the operating system's trusted certificate authorities for HTTPS.

The protocol is described in the [RDF4J REST API](https://rdf4j.org/documentation/reference/rest-api/)
and [transaction isolation documentation](https://rdf4j.org/documentation/programming/repository/).
The SPARQL integration CI runs the complete family publish/export/restore path
against a dedicated NativeStore repository; deterministic local protocol tests
also exercise rejected isolation, failures, response limits, and invalid locations.

## Consume build results in automation

Both `publication build-family` and `publication build-site` accept `--json`.
Successful builds print one JSON object to standard output. Logs and diagnostics
use standard error, including when verbosity or `RUST_LOG` enables tracing.
The result schema is:

```json
{
  "schema_version": 1,
  "publication_path": "/absolute/output/specification",
  "pdf_path": "/absolute/output/specification/document.pdf",
  "kg_path": "/absolute/output/documentation.nq",
  "plan": "urn:grapharch:publication-plan:...",
  "snapshot": "urn:grapharch:snapshot:..."
}
```

`publication_path` is the actual published HTML directory, suitable for upload
to static hosting; it follows the configured target destination. `pdf_path` is
`null` for `build-site`. `kg_path` identifies the separate whole-KG archive.
Family results also include `ontology_count` and `resource_count`. Failed builds
return an unsuccessful exit status and do not print a success result object.
