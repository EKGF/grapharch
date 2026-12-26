use clap::Subcommand;

#[derive(Subcommand)]
pub enum Commands {
    /// Build a static website from a file or directory, with sensible defaults.
    Build {
        #[command(flatten)]
        request: Box<crate::app::quick_build::BuildRequest>,
    },
    /// Serve the website on this computer: build it, rebuild it when a source
    /// changes, and reload the open pages.
    Serve {
        #[command(flatten)]
        request: Box<crate::app::serve::ServeRequest>,
    },
    /// Operate on the shared RDF documentation dataset.
    ///
    /// The main help leaves it out: `build` and `serve` are the commands to
    /// start with.
    #[command(hide = true)]
    Publication {
        #[command(subcommand)]
        command: Box<super::publication::PublicationCommand>,
    },
}
