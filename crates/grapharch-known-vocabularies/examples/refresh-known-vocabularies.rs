//! Regenerate `known-vocabulary-digests.ttl` from the official distributions
//! that `known-vocabularies.ttl` lists. A tool for maintainers of GraphArch,
//! which needs the network; run it with
//! `.scripts/refresh-known-vocabularies.sh`.
use std::path::Path;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let ontology = Path::new(env!("CARGO_MANIFEST_DIR")).join("ontology");
    grapharch_known_vocabularies::refresh(
        &ontology.join("known-vocabularies.ttl"),
        &ontology.join("known-vocabulary-digests.ttl"),
    )
    .await
}
