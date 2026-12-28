//! The kinds of output.
use {crate::namespace::term, oxrdf::NamedNode};

/// What an output is. Every output has exactly one of these; an inferred
/// output is also of the kind [`OutputKind::inferred`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OutputKind {
    /// A documentation website or a single HTML page.
    Website,
    /// The specification of an ontology or another subject.
    Specification,
    /// The specification of an ontology family.
    Family,
    /// A PDF.
    Pdf,
    /// An RDF file that a target publishes.
    Rdf,
}

impl OutputKind {
    pub const ALL: [Self; 5] = [
        Self::Website,
        Self::Specification,
        Self::Family,
        Self::Pdf,
        Self::Rdf,
    ];

    pub fn iri(self) -> NamedNode {
        term(match self {
            Self::Website => "WebsiteOutput",
            Self::Specification => "SpecificationOutput",
            Self::Family => "FamilyOutput",
            Self::Pdf => "PdfOutput",
            Self::Rdf => "RdfOutput",
        })
    }

    /// The kind of every output that no author declared, whatever else it is.
    pub fn inferred() -> NamedNode { term("InferredOutput") }

    /// The kind that covers the pages of all things. These are parts of a
    /// website, not outputs with a path of their own.
    pub fn things() -> NamedNode { term("ThingPages") }
}

#[cfg(test)]
mod tests {
    use {super::*, crate::declared_terms::Vocabulary, anyhow::Result};

    #[tokio::test]
    async fn the_ontology_declares_every_kind() -> Result<()> {
        let vocabulary = Vocabulary::shipped().await?;
        for kind in OutputKind::ALL
            .into_iter()
            .map(OutputKind::iri)
            .chain([OutputKind::inferred(), OutputKind::things()])
        {
            assert!(vocabulary.declares(kind.as_str()), "{kind}");
        }
        Ok(())
    }
}
