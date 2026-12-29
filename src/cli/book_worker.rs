//! The child processes that compile the books of a bookshelf. GraphArch starts
//! them itself; nobody types these commands.
use {
    crate::registry::renderers,
    anyhow::{Result, bail, ensure},
    clap::{Args, Subcommand},
    std::path::PathBuf,
    tokio::io::AsyncReadExt,
};

/// One job of a child process.
#[derive(Subcommand)]
pub enum BookWorkerCommand {
    /// Copy this program for the other child processes of one publication.
    Prepare {
        #[command(flatten)]
        coordinator: Coordinator,
    },
    /// Compile one book.
    Compile {
        #[command(flatten)]
        coordinator: Coordinator,
        #[arg(long)]
        main:        String,
    },
}

/// What the process that starts a child tells it.
#[derive(Args)]
pub struct Coordinator {
    #[arg(long)]
    root:            PathBuf,
    #[arg(long)]
    expected_engine: Option<String>,
    #[arg(long)]
    watch_parent:    bool,
}

impl BookWorkerCommand {
    pub async fn run(&self) -> Result<()> {
        match self {
            Self::Prepare { coordinator } => {
                coordinator
                    .supervise(renderers::prepare_book_worker(
                        &coordinator.root,
                    ))
                    .await
            },
            Self::Compile { coordinator, main } => {
                coordinator
                    .supervise(renderers::compile_book(&coordinator.root, main))
                    .await
            },
        }
    }
}

impl Coordinator {
    /// Do `job`, unless this is another engine than the coordinator's or the
    /// coordinator is gone.
    async fn supervise(
        &self,
        job: impl Future<Output = Result<()>>,
    ) -> Result<()> {
        if let Some(expected) = &self.expected_engine {
            ensure!(
                renderers::book_compiler_fingerprint() == *expected,
                "book worker compiler fingerprint mismatch"
            );
        }
        if !self.watch_parent {
            return job.await;
        }
        let mut parent = tokio::io::stdin();
        tokio::select! {
            result = job => {
                // The pending read of standard input would keep this process
                // alive, also when the job failed.
                std::process::exit(match result {
                    Ok(()) => 0,
                    Err(error) => {
                        eprintln!("error: {error:#}");
                        1
                    },
                })
            },
            _ = parent.read_u8() => bail!("book coordinator disconnected"),
        }
    }
}
