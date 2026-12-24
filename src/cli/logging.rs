use {
    super::Cli,
    tracing_subscriber::{EnvFilter, fmt},
};

impl Cli {
    /// Write log events to standard error at the level the verbosity flags
    /// select, unless the environment selects one.
    pub fn start_logging(&self) -> anyhow::Result<()> {
        let env_filter =
            EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                match self.verbose.log_level() {
                    Some(level) => EnvFilter::new(level.as_str()),
                    None => EnvFilter::new("fatal"),
                }
            });

        fmt()
            .with_writer(std::io::stderr)
            .with_env_filter(env_filter)
            .without_time()
            .with_target(false)
            .init();

        Ok(())
    }
}
