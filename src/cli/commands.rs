use clap::Subcommand;

#[derive(Subcommand)]
pub enum Commands {
    /// Build a static website from a file or directory, with sensible defaults.
    Build {
        #[command(flatten)]
        request: crate::app::quick_build::BuildRequest,
    },
    /// Operate on the shared RDF documentation dataset.
    Publication {
        #[command(subcommand)]
        command: Box<crate::app::cli::PublicationCommand>,
    },
}
