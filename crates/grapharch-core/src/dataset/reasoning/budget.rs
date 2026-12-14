//! Finite budgets every reasoning run executes within.
use {
    super::ReasoningConfig,
    inference_engine::reasoning::RunLimits,
    oxrdf::GraphName,
    std::{
        fmt,
        num::{NonZeroU32, NonZeroU64},
    },
};

/// Execution and scratch budgets of one reasoning run over one graph.
#[derive(Clone, Copy, Debug)]
pub struct ReasoningBudget {
    limits:        RunLimits,
    scratch_bytes: NonZeroU64,
}

impl ReasoningBudget {
    /// The budget every build reasons within.
    pub const DEFAULT: Self = Self::new(
        RunLimits::new(
            Self::DEFAULT_ROUNDS,
            Self::DEFAULT_INFERRED,
            Self::DEFAULT_MATCHES,
        ),
        Self::DEFAULT_SCRATCH_BYTES,
    );
    /// Novel consequences a build infers per graph: the closure of a
    /// hierarchy of several thousand classes, a large ontology such as FIBO.
    pub const DEFAULT_INFERRED: NonZeroU64 = NonZeroU64::new(250_000).unwrap();
    /// Cursor rows a build examines per graph, repeated probes included:
    /// a hundred per permitted consequence.
    pub const DEFAULT_MATCHES: NonZeroU64 =
        NonZeroU64::new(25_000_000).unwrap();
    /// Rounds a build allows, the final empty round included. Each round
    /// joins every known subclass pair, so a chain of length `n` closes in
    /// about `log2(n)` rounds; 64 is far past any real hierarchy.
    pub const DEFAULT_ROUNDS: NonZeroU32 = NonZeroU32::new(64).unwrap();
    /// Scratch bytes a build stages per graph: about 1 KiB for each
    /// collected or inferred tuple with its proof, for the permitted
    /// consequences and as many collected tuples.
    pub const DEFAULT_SCRATCH_BYTES: NonZeroU64 =
        NonZeroU64::new(512 * 1024 * 1024).unwrap();

    /// Explicit execution limits and scratch bytes.
    pub const fn new(limits: RunLimits, scratch_bytes: NonZeroU64) -> Self {
        Self { limits, scratch_bytes }
    }

    /// Reason over exactly one original logical graph within this budget.
    pub fn over(self, graph: GraphName) -> ReasoningConfig {
        ReasoningConfig::new(graph, self.limits, self.scratch_bytes)
    }
}

impl Default for ReasoningBudget {
    fn default() -> Self { Self::DEFAULT }
}

/// The staged scratch would exceed its byte budget.
#[derive(Debug)]
pub(super) struct ScratchExhausted;

impl fmt::Display for ScratchExhausted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("reasoning scratch byte limit exceeded")
    }
}

impl std::error::Error for ScratchExhausted {}
