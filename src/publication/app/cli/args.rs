//! Argument-heavy publication commands expand independently of the shared
//! Clap subcommand builder to bound transient parser stack use.

use {
    super::{
        BuildStoreOptions,
        Edition,
        ExplicitDefinitions,
        StoreOptions,
        edition,
    },
    crate::publication::core::dataset::reasoning::ReasoningBudget,
    clap::Args,
    std::path::PathBuf,
};

/// Inputs for a repository documentation site.
#[derive(Args)]
#[group(skip)]
pub struct BuildSiteArgs {
    /// Emit one versioned JSON result object on stdout; logs use stderr.
    #[arg(long)]
    pub(super) json:        bool,
    #[arg(long)]
    pub(super) source:      PathBuf,
    #[arg(long)]
    pub(super) definitions: PathBuf,
    #[arg(long)]
    pub(super) project:     String,
    #[arg(long)]
    pub(super) target:      String,
    #[arg(long)]
    pub(super) output_root: PathBuf,
    #[arg(long, default_value_t = 4)]
    pub(super) concurrency: usize,
    /// Edition of this build: `default` for the declared default branch,
    /// otherwise the branch slug, `pr-<number>` or release version.
    /// Required whenever the target renders a PDF.
    #[arg(long, value_parser = edition)]
    pub(super) edition:     Option<Edition>,
    /// Never ask the forge API for the Code and Repository chapters; use
    /// Git and package manifests only.
    #[arg(long)]
    pub(super) offline:     bool,
}

/// Inputs for an ontology-family build.
#[derive(Args)]
#[group(skip)]
pub struct BuildFamilyArgs {
    /// Emit one versioned JSON result object on stdout; logs use stderr.
    #[arg(long)]
    pub(super) json:             bool,
    #[command(flatten)]
    pub(super) backend:          Box<BuildStoreOptions>,
    /// YAML list of stable collector identities and endpoint graph
    /// queries.
    #[arg(long,conflicts_with_all=["source","local_repository","github","git_repository"])]
    pub(super) sparql_sources:   Option<PathBuf>,
    #[arg(long, required_unless_present_any = ["local_repository", "github", "git_repository", "sparql_sources"], conflicts_with_all = ["local_repository", "github", "git_repository"])]
    pub(super) source:           Option<PathBuf>,
    /// Read a local Git clone's working tree directly.
    #[arg(long, conflicts_with_all = ["github", "git_repository"])]
    pub(super) local_repository: Option<PathBuf>,
    /// Read OWNER/REPO on GitHub through a bare Git cache.
    #[arg(long, conflicts_with = "git_repository")]
    pub(super) github:           Option<String>,
    /// Read any remote Git URL through a bare Git cache.
    #[arg(long)]
    pub(super) git_repository:   Option<String>,
    /// Branch, full tag ref, or commit ID (defaults to remote HEAD).
    #[arg(long)]
    pub(super) git_ref:          Option<String>,
    /// Bare-cache parent directory (defaults to the system temp cache).
    #[arg(long)]
    pub(super) git_cache:        Option<PathBuf>,
    #[command(flatten)]
    pub(super) explicit:         Box<ExplicitDefinitions>,
    #[arg(long)]
    pub(super) output_root:      PathBuf,
    #[arg(long, default_value_t = 4)]
    pub(super) concurrency:      usize,
    /// Edition of this build: `default` for the declared default branch,
    /// otherwise the branch slug, `pr-<number>` or release version.
    /// Required whenever the target renders a PDF.
    #[arg(long, value_parser = edition)]
    pub(super) edition:          Option<Edition>,
}

/// Inputs and limits for a reasoning run.
#[derive(Args)]
#[group(skip)]
pub struct ReasonArgs {
    #[command(flatten)]
    pub(super) store:         StoreOptions,
    #[arg(long)]
    pub(super) project:       String,
    #[arg(long, value_parser = ["rdfs-subclass"], default_value = "rdfs-subclass")]
    pub(super) profile:       String,
    /// Select one original named graph by its IRI.
    #[arg(
        long,
        required_unless_present = "default_graph",
        conflicts_with = "default_graph"
    )]
    pub(super) graph:         Option<String>,
    /// Select the original default graph.
    #[arg(long)]
    pub(super) default_graph: bool,
    /// Most rounds, the final empty round included.
    #[arg(long, default_value_t = ReasoningBudget::DEFAULT_ROUNDS)]
    pub(super) rounds:        std::num::NonZeroU32,
    /// Most novel consequences.
    #[arg(long, default_value_t = ReasoningBudget::DEFAULT_INFERRED)]
    pub(super) inferred:      std::num::NonZeroU64,
    /// Most examined cursor rows.
    #[arg(long, default_value_t = ReasoningBudget::DEFAULT_MATCHES)]
    pub(super) matches:       std::num::NonZeroU64,
    /// Most staged scratch bytes.
    #[arg(long, default_value_t = ReasoningBudget::DEFAULT_SCRATCH_BYTES)]
    pub(super) scratch_bytes: std::num::NonZeroU64,
}
