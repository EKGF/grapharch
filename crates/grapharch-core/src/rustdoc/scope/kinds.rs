//! The kinds of Rust items, and the names they compete for.
use super::Symbol;

/// The names among which one stands for one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Namespace {
    Types,
    Values,
}

impl Namespace {
    pub(super) fn of(kind: &str) -> Self {
        match kind {
            "function" |
            "method" |
            "constant" |
            "associated constant" |
            "static" |
            "field" => Self::Values,
            _ => Self::Types,
        }
    }
}

impl Symbol {
    /// Whether the disambiguator `kind` admits this item.
    pub(super) fn is_a(&self, kind: &str) -> bool {
        match kind {
            "constant" => {
                matches!(
                    self.kind.as_str(),
                    "constant" | "associated constant"
                )
            },
            "module" => {
                matches!(
                    self.kind.as_str(),
                    "module" |
                        "library" |
                        "binary" |
                        "example" |
                        "test" |
                        "benchmark"
                )
            },
            "function" => {
                matches!(self.kind.as_str(), "function" | "method")
            },
            "type" => {
                matches!(
                    self.kind.as_str(),
                    "struct" |
                        "enum" |
                        "trait" |
                        "union" |
                        "type alias" |
                        "associated type"
                )
            },
            _ => self.kind == kind,
        }
    }
}
