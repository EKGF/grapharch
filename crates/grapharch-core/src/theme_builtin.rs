//! The engine-owned theme catalogue in `ontology/themes.ttl`.
use {
    crate::namespace::{NAMESPACE, term},
    oxrdf::NamedNode,
};

/// A catalogue theme. Its identity also selects the bundled HTML and website
/// skins; consumer themes inherit the skin of their nearest catalogue ancestor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Reader,
    Repository,
    Specification,
    Overview,
    Ekgf,
    EkgfProject,
    EkgfSite,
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
        Self::EkgfSite,
    ];

    fn local(self) -> &'static str {
        match self {
            Self::Reader => "ReaderTheme",
            Self::Repository => "RepositoryTheme",
            Self::Specification => "SpecificationTheme",
            Self::Overview => "OverviewTheme",
            Self::Ekgf => "EkgfTheme",
            Self::EkgfProject => "EkgfProjectTheme",
            Self::EkgfSite => "EkgfSiteTheme",
        }
    }

    pub fn iri(self) -> NamedNode { term(self.local()) }

    pub fn website_skin(self) -> bool {
        matches!(
            self,
            Self::Reader |
                Self::Repository |
                Self::Ekgf |
                Self::EkgfProject |
                Self::EkgfSite
        )
    }

    /// Why `theme`, which nothing declares, cannot be used, and what to write
    /// instead when its name is in the GraphArch namespace.
    pub(crate) fn undeclared(theme: &NamedNode) -> String {
        let fact = format!("{theme} is not a declared ga:Theme");
        match theme.as_str().strip_prefix(NAMESPACE) {
            None => fact,
            Some("EkgfDocumentationTheme") => {
                format!(
                    "{fact}: GraphArch no longer has it; write ga:{} instead",
                    Self::Ekgf.local()
                )
            },
            Some(_) => {
                format!(
                    "{fact}; the themes of GraphArch are ga:{}",
                    Self::ALL.map(Self::local).join(", ga:")
                )
            },
        }
    }

    pub fn from_iri(iri: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| &theme.iri() == iri)
    }
}
