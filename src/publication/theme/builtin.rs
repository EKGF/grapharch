//! The engine-owned theme catalogue in `docs/other/ontology/themes.ttl`.
use {crate::publication::term, oxrdf::NamedNode};

/// A catalogue theme. Its identity also selects the bundled HTML and website
/// skins; consumer themes inherit the skin of their nearest catalogue ancestor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Builtin {
    Reader,
    Repository,
    Specification,
    Overview,
    Ekgf,
    EkgfProject,
    EkgfDocumentation,
}

impl Builtin {
    // bounded: the fixed catalogue.
    const ALL: [Self; 7] = [
        Self::Reader,
        Self::Repository,
        Self::Specification,
        Self::Overview,
        Self::Ekgf,
        Self::EkgfProject,
        Self::EkgfDocumentation,
    ];

    fn local(self) -> &'static str {
        match self {
            Self::Reader => "ReaderTheme",
            Self::Repository => "RepositoryTheme",
            Self::Specification => "SpecificationTheme",
            Self::Overview => "OverviewTheme",
            Self::Ekgf => "EkgfTheme",
            Self::EkgfProject => "EkgfProjectTheme",
            Self::EkgfDocumentation => "EkgfDocumentationTheme",
        }
    }

    pub(crate) fn iri(self) -> NamedNode { term(self.local()) }

    /// Whether the theme is a bundled website skin, which owns its screen
    /// values; Specification and Overview contribute screen token overrides.
    /// Whether websites of this theme use the repository layout, with the
    /// generated header, sidebar and footer.
    pub(crate) fn repository_layout(self) -> bool {
        matches!(
            self,
            Self::Repository |
                Self::Reader |
                Self::Specification |
                Self::Overview
        )
    }

    pub(crate) fn website_skin(self) -> bool {
        matches!(
            self,
            Self::Reader |
                Self::Repository |
                Self::Ekgf |
                Self::EkgfProject |
                Self::EkgfDocumentation
        )
    }

    pub(crate) fn from_iri(iri: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| &theme.iri() == iri)
    }
}
