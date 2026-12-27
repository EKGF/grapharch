# FIBO Business Entities

This showcase documents the **complete `BE/` directory** of the official
[EDM Council FIBO repository](https://github.com/edmcouncil/fibo/tree/33a92cd34285d532c158da97bb42add089f135d3/BE),
pinned to commit `33a92cd34285d532c158da97bb42add089f135d3`.

The explicit inventory contains all 48 RDF/XML documents (1,064,379 source bytes),
including domain and module metadata, aggregation ontologies and regional
reference individuals. The source declares 216 OWL classes, 84 object properties,
9 datatype properties and 651 named individuals. These are declaration counts,
not a claim of distinct inferred entities. Within the BE namespace, the inputs
explicitly declare 199 distinct classes and 92 distinct object/datatype
properties; the source files also repeat some external declarations.

The HTML publication has an overview and individual ontology pages. A combined
PDF and the retained documentation KG are also produced. Module membership comes
from FIBO's own `Module` and `dct:hasPart` assertions rather than a second manual
directory hierarchy.

## Scope and imports

The 43 distinct direct imports outside this BE inventory remain external
references. They belong to FIBO Foundations, OMG Commons and OMG LCC. The
collector does not fetch an implicit import closure or perform reasoning. This
is the full BE source module, **not the whole FIBO ontology**. Unavailable external
definitions are not invented or silently copied from another release.

## Source provenance and license

Every `ga:rdfDocument` IRI in `showcase.ttl` names the immutable Git commit. The RDF URL collector
retains each original source URL and content digest alongside its assertions.
The original MIT notices, copyright holders and years
embedded in the ontologies remain in the documentation graph and publication.
Eight of the module metadata files carry no notice of their own, so
[`sources/LICENSE`](sources/LICENSE) is upstream's MIT license from the
[pinned commit](https://github.com/edmcouncil/fibo/blob/33a92cd34285d532c158da97bb42add089f135d3/LICENSE).

This is an unofficial GraphArch documentation preview, not an EDM Council or OMG
approved replacement specification.

## Pinned copies

[`sources/`](sources/) holds a byte-for-byte copy of each document
(`.gitattributes` disables line-ending conversion), verified against the Git
object ids of the pinned commit. `showcase.ttl` records each copy as a
`ga:copiedSource` with the URL it was copied from (`ga:copiedFrom`) and its
SHA-256 `ga:contentDigest`. The RDF URL Collector reads a document's copy
instead of the network once its digest verifies; a copy that does not match its
digest fails the showcase.

The documents cannot change at a pinned commit, but fetching them took 48
requests per build, and one refused or dropped request left one ontology out
and failed the whole family. To move to another commit, replace the URLs and the
files, and update the digests.

## Run

The gallery builds this registered example automatically.

The acceptance test collects all sources, exports the KG, deletes its local
configuration, restores into a fresh dataset, and renders HTML and PDF:

```sh
cargo nextest run --test publishing --run-ignored only --no-capture -E 'test(fibo_showcase::fibo_be_renders)'
```

It requires the configured PlantUML executable, just like the other ontology
showcases. Failures block publication; there is no stale
artifact substitution.
