//! Bounded observations, distinct from publication pages and deployments.
use anyhow::{Result, ensure};

pub(super) const MAX_OPERATIONS: usize = 4096;
#[derive(Default)]
pub(super) struct Operation {
    pub method:  String,
    pub path:    String,
    pub summary: String,
    pub detail:  String,
    pub handler: String,
    pub line:    usize,
}
pub(super) struct Api {
    pub key:         String,
    pub name:        String,
    pub framework:   &'static str,
    pub detail:      String,
    pub operations:  Vec<Operation>, /* bounded: MAX_OPERATIONS per source
                                      * file. */
    pub diagnostics: Vec<String>, /* bounded: syntax nodes of a capped
                                   * source file. */
}
impl Api {
    pub fn new(key: &str, framework: &'static str) -> Self {
        Self {
            key: key.into(),
            name: key.into(),
            framework,
            detail: String::new(),
            operations: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    pub fn push(&mut self, mut operation: Operation) -> Result<()> {
        ensure!(
            self.operations.len() < MAX_OPERATIONS,
            "API exceeds {MAX_OPERATIONS} operations"
        );
        ensure!(
            operation.path.starts_with('/'),
            "API path must start with /: {}",
            operation.path
        );
        operation.method.make_ascii_uppercase();
        ensure!(
            !self.operations.iter().any(|op| {
                op.method == operation.method && op.path == operation.path
            }),
            "duplicate API operation {} {}",
            operation.method,
            operation.path
        );
        self.operations.push(operation);
        Ok(())
    }
}
pub(super) fn method(name: &str) -> bool {
    matches!(
        name,
        "get" |
            "put" |
            "post" |
            "delete" |
            "options" |
            "head" |
            "patch" |
            "trace"
    )
}
