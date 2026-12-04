use {
    super::Commands,
    clap::{CommandFactory, Parser},
    std::path::PathBuf,
    tracing::debug,
};

#[derive(Parser)]
#[command(version, long_version = concat!(env!("GRAPHARCH_BUILD_LABEL"), "\n", env!("GRAPHARCH_BUILD_DETAILS")), about, long_about = None)]
pub struct Cli {
    #[command(flatten)]
    pub verbose: clap_verbosity_flag::Verbosity,

    /// In case you have one particular input file, such as an OWL ontology,
    /// specify the path to the file
    #[arg(short, long, value_name = "FILE")]
    pub file: Option<PathBuf>,

    /// Sets a custom config file (not yet implemented)
    #[arg(short, long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Build everything, then exit nonzero when a quality issue is at or
    /// above SEVERITY (error, or warning with `--strict=warning`).
    #[arg(
        long,
        global = true,
        value_name = "SEVERITY",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "error",
        conflicts_with = "fail_fast"
    )]
    pub strict: Option<crate::publication::diagnostics::Severity>,

    /// Stop at the first content or source error instead of reporting it as
    /// a quality issue.
    #[arg(long, global = true, conflicts_with = "strict")]
    pub fail_fast: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

impl Cli {
    /// What content and source errors do to this run. Without `--strict` or
    /// `--fail-fast` they become quality issues and the run succeeds.
    pub fn policy(&self) -> crate::publication::build_policy::BuildPolicy {
        crate::publication::build_policy::BuildPolicy::from_flags(
            self.strict,
            self.fail_fast,
        )
    }

    pub fn log_info(&self) {
        if self.verbose.is_present() {
            debug!("The user specified the verbose or silent flag");
            debug!("log level: {:?}", self.verbose.log_level());
        }
        // You can check the value provided by positional arguments, or option
        // arguments
        if let Some(file) = self.file.as_deref() {
            debug!("Input file specified: {}", file.display());
        }

        if let Some(config_path) = self.config.as_deref() {
            debug!("Value for config: {}", config_path.display());
        }
    }

    /// Show help and exit if no command is provided
    pub fn check_for_help(&self) {
        if self.command.is_none() {
            let _ = <Self as CommandFactory>::command().print_help();
            std::process::exit(0);
        }
    }
}
