//! Where the pages of a website have their links, for the issues about them.
use {grapharch_core::diagnostics::SourceLocation, std::collections::HashMap};

/// The line of each reference that a build can report, by the source of its
/// page and as it is written.
#[derive(Debug, Default)]
pub(crate) struct ReferenceLines(
    // bounded: the capacity for references.
    HashMap<(String, String), u32>,
);

impl ReferenceLines {
    /// Keep the line of one more reference, unless there are `capacity`. An
    /// issue about a reference beyond that names only the file.
    pub(super) fn keep(
        &mut self,
        reference: &(String, String),
        line: u32,
        capacity: usize,
    ) {
        if self.0.len() < capacity {
            self.0.insert(reference.clone(), line);
        }
    }

    /// The place in `source` of its link to `original`.
    pub(crate) fn place(&self, source: &str, original: &str) -> SourceLocation {
        SourceLocation {
            file: source.to_owned(),
            line: self
                .0
                .get(&(source.to_owned(), original.to_owned()))
                .copied(),
        }
    }
}
