//! Distinct identities for sections and subsections, so neither can be passed
//! where the other, or an arbitrary resource, is expected.
use {crate::publication::term, oxrdf::NamedNode, std::fmt};

/// The IRI of a `ga:SiteSection`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SectionIri(NamedNode);

impl SectionIri {
    pub(crate) fn new(iri: NamedNode) -> Self { Self(iri) }

    /// `ga:DocumentationSection`, the section of authored pages, whose
    /// landing page is the home page.
    pub(crate) fn documentation() -> Self { Self(term("DocumentationSection")) }

    /// `ga:ProjectSection`, the authored project pages a project home page
    /// leads; the header lists them itself, so the section has no tab.
    pub(crate) fn project() -> Self { Self(term("ProjectSection")) }

    /// `ga:SpecsSection`, the rendered specification editions a website
    /// publishes.
    pub(crate) fn specs() -> Self { Self(term("SpecsSection")) }

    /// `ga:RepositorySection`, whose pages the website renders from the
    /// repository facts.
    pub(crate) fn repository() -> Self { Self(term("RepositorySection")) }

    pub(crate) fn as_named_node(&self) -> &NamedNode { &self.0 }

    pub(crate) fn as_str(&self) -> &str { self.0.as_str() }
}

impl fmt::Display for SectionIri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
}

/// The IRI of a `ga:SiteSubsection`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SubsectionIri(NamedNode);

impl SubsectionIri {
    pub(crate) fn new(iri: NamedNode) -> Self { Self(iri) }

    pub(crate) fn as_named_node(&self) -> &NamedNode { &self.0 }
}

impl fmt::Display for SubsectionIri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
}
