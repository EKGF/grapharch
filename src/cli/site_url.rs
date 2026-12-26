//! `grapharch site-url`: print the public address that a build would find.
use {
    anyhow::{Context, Result},
    clap::Args,
    grapharch_collectors_repository::SiteAddressFinder,
    grapharch_core::{network::Network, repository::forge::ForgeRepository},
    std::path::PathBuf,
};

#[derive(Args)]
pub struct SiteUrlRequest {
    /// A directory in the repository that publishes the website.
    #[arg(default_value = ".")]
    pub source:     PathBuf,
    /// The repository's address, when it is not checked out.
    #[arg(long, value_name = "URL", conflicts_with = "source")]
    pub repository: Option<String>,
}

impl SiteUrlRequest {
    /// Print the address, or fail with the reason why it is not known.
    pub async fn print(&self) -> Result<()> {
        let finder = SiteAddressFinder::new(Network::online());
        let address = match &self.repository {
            Some(remote) => {
                let repository = ForgeRepository::from_remote(remote)?
                    .with_context(|| {
                        format!("{remote} is not a GitHub repository")
                    })?;
                finder.of_repository(&repository).await?
            },
            None => finder.of_source(&self.source).await?,
        };
        println!("{address}");
        Ok(())
    }
}
