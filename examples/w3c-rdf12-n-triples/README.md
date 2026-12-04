# RDF 1.2 N-Triples reference showcase

This is the primary W3C specification reference, using the unchanged published
23 October 2026 Working Draft. `showcase.ttl` records, as RDF on the showcase, the source URLs and SHA-256 digests of the copied inputs.


Run `cargo run --example publish_showcase -- --w3c`.
The upstream source contains an unresolved `#must-signal-errors` reference,
already marked as broken by ReSpec. GraphArch records this as an
`unresolved-native-reference` quality issue in the KG and adds an errors
addendum to both HTML and PDF. With `--strict`, the command exits with an error
after producing the preview; with `--fail-fast`, rendering stops.

Artifacts are written under `output/pdf/grapharch-w3c-rdf12-n-triples`.
The renderer consumes the collected KG and pinned publication plan. It does not
execute ReSpec or reread the original source during rendering. Modern metadata,
contributors, front-matter contents, native anchors, examples, grammar tables,
and bibliography are retained. Exact visual parity remains a separate acceptance
goal; this showcase does not claim pixel-identical W3C output.
