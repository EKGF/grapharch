use {
    clap::Parser,
    grapharch::cli::{Cli, Commands, publication},
};

async fn run() -> anyhow::Result<()> {
    let mut cli = Cli::parse();

    cli.start_logging()?;

    cli.log_info();

    let (policy, listing) = (cli.policy(), cli.listing());
    match &mut cli.command {
        // Keep command execution off the startup dispatch future’s stack.
        Commands::Build { request } => {
            request.options.listing = listing;
            Box::pin(request.build(policy)).await
        },
        Commands::Serve { request } => {
            request.options.listing = listing;
            Box::pin(request.serve(policy)).await
        },
        Commands::SiteUrl { request } => Box::pin(request.print()).await,
        Commands::Query { request } => Box::pin(request.run()).await,
        Commands::Mcp { request } => request.serve().await,
        Commands::BookWorker { command } => Box::pin(command.run()).await,
        Commands::Publication { command } => {
            Box::pin(publication::run(command, policy, listing)).await
        },
    }
}

/// The stack of the thread that runs the build: its futures nest deeply,
/// and the main thread of some platforms (Windows) holds only 1 MiB.
const BUILD_STACK_BYTES: usize = 16 * 1024 * 1024;

fn main() {
    let thread = std::thread::Builder::new()
        .name("grapharch".to_owned())
        .stack_size(BUILD_STACK_BYTES)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|runtime| runtime.block_on(run()))
        });
    let outcome = match thread {
        Ok(handle) => {
            handle
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the build panicked")))
        },
        Err(error) => Err(anyhow::Error::from(error)),
    };
    if let Err(e) = outcome {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn startup_dispatch_future_is_bounded() {
        let size = std::mem::size_of_val(&super::run());
        assert!(
            size <= 16 * 1024,
            "startup future occupies {size} bytes"
        );
    }
}
