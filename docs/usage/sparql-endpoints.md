---
title: SPARQL endpoints
parent: Usage
nav_order: 8
permalink: /usage/sparql-endpoints/
grapharch:
  subject: urn:grapharch:docs:topic:sparql-endpoints
---

# Collect from SPARQL endpoints

GraphArch can collect ontologies, SHACL shapes, and other RDF from an existing
SPARQL endpoint.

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

A [SPARQL endpoint collector](../collectors/sparql-endpoints.md) in the
publication definitions reads an endpoint in `grapharch build`, with a
[login](#log-in-to-an-endpoint) if it needs one.

Each configured collector makes one `CONSTRUCT` or `DESCRIBE` request and owns
one isolated source contribution. Use separate collector identities for distinct
queries against the same endpoint. The response must identify its RDF serialization with `Content-Type`.
GraphArch checks response limits, computes its source revision, normalizes blank
nodes, and streams parsed assertions through its bounded graph writer. A bounded
temporary file allows stable revision-scoped blank-node identities without
holding the result graph in memory. Failed requests or malformed RDF do not
replace the last successful contribution and block new assembly.

Source queries run concurrently with the configured collection concurrency.
GraphArch does not automatically fetch ontology imports or query other endpoints.
An endpoint query produces an observed result revision; it does not claim that
independent queries all observed the source endpoint at the same instant.
