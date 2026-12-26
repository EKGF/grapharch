use {
    super::Commands,
    clap::Parser,
    grapharch_core::issue_listing::IssueListing,
    tracing::debug,
};

#[derive(Parser)]
#[command(version, long_version = const_format::concatcp!(grapharch_render_engine::generator_build::BUILD_LABEL, "\n", grapharch_render_engine::generator_build::BUILD_DETAILS), about, long_about = None)]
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
    pub strict: Option<grapharch_core::diagnostics::Severity>,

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
    pub fn policy(&self) -> grapharch_core::build_policy::BuildPolicy {
        grapharch_core::build_policy::BuildPolicy::from_flags(
            self.strict,
            self.fail_fast,
        )
    }

    /// Which quality issues are printed.
    pub fn listing(&self) -> IssueListing {
        // The default level is that of errors.
        if self.verbose.log_level() >
            Some(clap_verbosity_flag::log::Level::Error)
        {
            IssueListing::All
        } else {
            IssueListing::Summary
        }
    }

    pub fn log_info(&self) {
        if self.verbose.is_present() {
            debug!("The user specified the verbose or silent flag");
            debug!("log level: {:?}", self.verbose.log_level());
        }
    }
}
