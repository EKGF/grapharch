//! Resource budgets shared across stages.

/// Maximum size of one RDF source.
pub const MAX_RDF_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum collector uses one project may configure over a Git tree.
pub const COLLECTOR_USES: usize = 64;
/// Maximum size of one Fletcher diagram source.
pub(crate) const FLETCHER_MAX_SOURCE: usize = 128 * 1024;
/// Maximum generated code-reference pages of one project.
pub(crate) const CODE_MAX_PAGES: usize = 8192;
