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
    /// Print the public address of the website that a repository publishes, as
    /// `grapharch build` finds it.
    SiteUrl {
        #[command(flatten)]
        request: super::site_url::SiteUrlRequest,
    },
    /// Ask the documentation graph of a build a SPARQL SELECT query.
    Query {
        #[command(flatten)]
        request: crate::app::query::QueryRequest,
    },
    /// Serve the documentation graph of a build to an MCP client over
    /// standard input and output, read-only.
    Mcp {
        #[command(flatten)]
        request: crate::app::mcp::McpRequest,
    },
    /// Compile the books of a bookshelf in a child process.
    #[command(hide = true)]
    BookWorker {
        #[command(subcommand)]
        command: super::book_worker::BookWorkerCommand,
    },
    /// Commands for maintainers of GraphArch.
    #[command(hide = true)]
    Publication {
        #[command(subcommand)]
        command: Box<super::publication::PublicationCommand>,
    },
}
