use {
    clap::Parser,
    grapharch::{
        cli::{Cli, Commands},
        util::setup_tracing,
    },
};

async fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();

    setup_tracing(cli.verbose)?;

    cli.log_info();

    match &cli.command {
        // Keep command execution off the startup dispatch future’s stack.
        Commands::Build { request } => {
            Box::pin(request.build(cli.policy())).await
        },
        Commands::Publication { command } => {
            Box::pin(grapharch::publication::app::cli::run(
                command,
                cli.policy(),
            ))
            .await
        },
    }
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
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
