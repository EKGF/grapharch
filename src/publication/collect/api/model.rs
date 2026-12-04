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
    bytes:           usize,
    pub key:         String,
    pub name:        String,
    pub framework:   &'static str,
    pub detail:      String,
    pub operations:  Vec<Operation>, /* bounded: MAX_OPERATIONS per source
                                      * file. */
    pub mounts:      Vec<(String, String)>, /* bounded: include_router calls
                                             * in a capped source. */
    pub diagnostics: Vec<String>, /* bounded: syntax nodes of a capped
                                   * source file. */
}
impl Api {
    pub fn new(key: &str, framework: &'static str) -> Self {
        Self {
            bytes: 0,
            key: key.into(),
            name: key.into(),
            framework,
            detail: String::new(),
            operations: Vec::new(),
            diagnostics: Vec::new(),
            mounts: Vec::new(),
        }
    }

    pub fn push(&mut self, mut operation: Operation) -> Result<()> {
        ensure!(
            self.operations.len() < MAX_OPERATIONS,
            "API exceeds {MAX_OPERATIONS} operations"
        );
        ensure!(
            operation.path.len() <= 8192,
            "API route path exceeds 8192 byte budget"
        );
        ensure!(
            operation.path.starts_with('/'),
            "API path must start with /: {}",
            operation.path
        );
        self.bytes += operation.method.len() +
            operation.path.len() +
            operation.summary.len() +
            operation.detail.len() +
            operation.handler.len();
        ensure!(
            self.bytes <= 32 * 1024 * 1024,
            "API metadata exceeds 32 MiB"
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

// The parser admits each completed API before retaining the next one.
pub(super) fn charge(api: &Api, bytes: &mut usize) -> Result<()> {
    *bytes += api.bytes +
        api.key.len() +
        api.name.len() +
        api.detail.len() +
        api.mounts
            .iter()
            .map(|(target, prefix)| target.len() + prefix.len())
            .sum::<usize>() +
        api.diagnostics.iter().map(String::len).sum::<usize>();
    ensure!(
        *bytes <= 32 * 1024 * 1024,
        "API source metadata exceeds 32 MiB budget"
    );
    Ok(())
}
