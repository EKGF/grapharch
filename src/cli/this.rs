use {super::Commands, clap::Parser, tracing::debug};

#[derive(Parser)]
#[command(version, long_version = concat!(env!("GRAPHARCH_BUILD_LABEL"), "\n", env!("GRAPHARCH_BUILD_DETAILS")), about, long_about = None)]
pub struct Cli {
    #[command(flatten)]
    pub verbose: clap_verbosity_flag::Verbosity,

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
    pub strict: Option<crate::publication::core::diagnostics::Severity>,

    /// Stop at the first content or source error instead of reporting it as
    /// a quality issue.
    #[arg(long, global = true, conflicts_with = "strict")]
    pub fail_fast: bool,

    #[command(subcommand)]
    pub command: Commands,
}

impl Cli {
    /// What content and source errors do to this run. Without `--strict` or
    /// `--fail-fast` they become quality issues and the run succeeds.
    pub fn policy(
        &self,
    ) -> crate::publication::core::build_policy::BuildPolicy {
        crate::publication::core::build_policy::BuildPolicy::from_flags(
            self.strict,
            self.fail_fast,
        )
    }

    pub fn log_info(&self) {
        if self.verbose.is_present() {
            debug!("The user specified the verbose or silent flag");
            debug!("log level: {:?}", self.verbose.log_level());
        }
    }
}
