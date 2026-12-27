//! The order of what GraphArch puts above the terms on the page of an RDF
//! file. Several documentors write these parts, and a page can have each of
//! them, so each has a place of its own.

/// A part above the terms of a file's page, in the order of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageOpening {
    /// The file is a copy of an ontology that is published elsewhere.
    CopyNotice,
    /// The summary of the ontology the file declares, or else the
    /// ontologies the file is part of.
    Ontology,
    /// The subjects the page has no room for.
    OmittedSubjects,
}

impl PageOpening {
    /// The order of the first term, after every part above the terms.
    pub(super) const TERMS: u32 = Self::OmittedSubjects.order() + 1;

    pub(super) const fn order(self) -> u32 { self as u32 }
}
