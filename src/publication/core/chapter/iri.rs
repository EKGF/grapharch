//! Distinct identities for chapters and sections, so neither can be passed
//! where the other, or an arbitrary resource, is expected.
use {crate::publication::core::namespace::term, oxrdf::NamedNode, std::fmt};

/// The IRI of a `ga:Chapter`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ChapterIri(NamedNode);

impl ChapterIri {
    pub(crate) fn new(iri: NamedNode) -> Self { Self(iri) }

    /// `ga:DocumentationChapter`, the chapter of authored pages, whose
    /// landing page is the home page.
    pub(crate) fn documentation() -> Self { Self(term("DocumentationChapter")) }

    /// `ga:ProjectChapter`, the authored project pages a project home page
    /// leads; the header lists them itself, so the chapter has no tab.
    pub(crate) fn project() -> Self { Self(term("ProjectChapter")) }

    /// `ga:SpecsChapter`, the rendered specification editions a website
    /// publishes.
    pub(crate) fn specs() -> Self { Self(term("SpecsChapter")) }

    /// `ga:RepositoryChapter`, whose pages the website renders from the
    /// repository facts.
    pub(crate) fn repository() -> Self { Self(term("RepositoryChapter")) }

    /// `ga:CodeChapter`, the generated pages of the source code.
    pub(crate) fn code() -> Self { Self(term("CodeChapter")) }

    /// `ga:DataChapter`, the generated pages of data and metadata.
    pub(crate) fn data() -> Self { Self(term("DataChapter")) }

    pub(crate) fn as_named_node(&self) -> &NamedNode { &self.0 }

    pub(crate) fn as_str(&self) -> &str { self.0.as_str() }
}

impl fmt::Display for ChapterIri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
}

/// The IRI of a `ga:Section`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ChapterSectionIri(NamedNode);

impl ChapterSectionIri {
    pub(crate) fn new(iri: NamedNode) -> Self { Self(iri) }

    pub(crate) fn as_named_node(&self) -> &NamedNode { &self.0 }
}

impl fmt::Display for ChapterSectionIri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
}
