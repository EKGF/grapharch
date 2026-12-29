//! Regenerate `known-vocabulary-digests.ttl` from the official distributions
//! that `known-vocabularies.ttl` lists. A tool for maintainers of GraphArch,
//! which needs the network; run it with
//! `.scripts/refresh-known-vocabularies.sh`.
use std::{path::Path, process::ExitCode};

#[tokio::main]
async fn main() -> anyhow::Result<ExitCode> {
    let ontology = Path::new(env!("CARGO_MANIFEST_DIR")).join("ontology");
    let refreshed = grapharch_known_vocabularies::refresh(
        &ontology.join("known-vocabularies.ttl"),
        &ontology.join("known-vocabulary-digests.ttl"),
    )
    .await?;
    if refreshed.is_unchanged() {
        return Ok(ExitCode::SUCCESS);
    }
    eprint!("\n{refreshed}");
    Ok(ExitCode::FAILURE)
}
