//! The hidden `publication` commands, for maintainers of GraphArch.

use {anyhow::Result, clap::Subcommand, std::path::PathBuf};

/// Commands for maintainers of GraphArch.
#[derive(Subcommand)]
pub enum PublicationCommand {
    /// Regenerate the known-vocabulary registry's canonical hashes and term
    /// digests from the official distributions it lists. It needs the
    /// network, and no build runs it.
    RefreshKnownVocabularies {
        /// The hand-maintained `known-vocabularies.ttl`.
        #[arg(long)]
        registry: PathBuf,
        /// The generated `known-vocabulary-digests.ttl` to write.
        #[arg(long)]
        output:   PathBuf,
    },
}

impl PublicationCommand {
    /// Runs the command.
    pub async fn run(&self) -> Result<()> {
        match self {
            Self::RefreshKnownVocabularies { registry, output } => {
                grapharch_known_vocabularies::refresh(registry, output).await
            },
        }
    }
}
