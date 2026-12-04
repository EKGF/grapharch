//! Where the terms of an IRI namespace are documented: one model shared by
//! every source of such knowledge, a registered sibling website's
//! `ga:termNamespace` or an entry of a registry of known vocabularies.
use {
    crate::publication::stable_route::{
        IriSlug,
        ONTOLOGIES,
        TermAnchor,
        namespace,
    },
    anyhow::{Result, ensure},
    url::Url,
};

/// Most namespaces one publication maps to term pages.
pub(crate) const MAX_TARGETS: usize = 4096;
/// The placeholder of a [`TermPage::Pattern`] that takes a term's local name.
pub(crate) const LOCAL_NAME: &str = "{local}";

/// An IRI prefix whose terms share one place of documentation: an absolute
/// `http(s)` IRI ending in `/` or `#`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TermNamespace(String);

impl TermNamespace {
    pub(crate) fn try_new(value: &str) -> Result<Self> {
        let url = Url::parse(value)?;
        ensure!(
            matches!(url.scheme(), "http" | "https") &&
                url.host_str().is_some() &&
                url.query().is_none() &&
                (value.ends_with('/') || value.ends_with('#')),
            "term namespace {value} must be an absolute HTTP(S) IRI ending in \
             / or #"
        );
        Ok(Self(value.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }

    /// Whether `iri` names a term of this namespace (not the namespace
    /// itself).
    fn contains(&self, iri: &str) -> bool {
        iri.len() > self.0.len() && iri.starts_with(&self.0)
    }
}

/// How a documented term's page is addressed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TermPage {
    /// A GraphArch website at this directory URL: each term is on the page
    /// of the ontology named by its namespace, at its term anchor, as the
    /// stable route scheme lays them out.
    Site(Url),
    /// A URL pattern in which [`LOCAL_NAME`] takes the term's local name,
    /// such as `https://www.w3.org/TR/owl2-syntax/#{local}`.
    Pattern(String),
}

impl TermPage {
    /// A directory URL of a GraphArch website.
    pub(crate) fn site(url: Url) -> Result<Self> {
        ensure!(
            matches!(url.scheme(), "http" | "https") &&
                url.path().ends_with('/') &&
                url.query().is_none() &&
                url.fragment().is_none(),
            "term page site {url} must be an HTTP(S) directory URL"
        );
        Ok(Self::Site(url))
    }

    /// A URL pattern with exactly one [`LOCAL_NAME`] placeholder.
    pub(crate) fn pattern(value: &str) -> Result<Self> {
        ensure!(
            value.matches(LOCAL_NAME).count() == 1 &&
                Url::parse(&value.replace(LOCAL_NAME, "x")).is_ok_and(
                    |url| matches!(url.scheme(), "http" | "https")
                ),
            "term page pattern {value} must be an HTTP(S) URL with one \
             {LOCAL_NAME}"
        );
        Ok(Self::Pattern(value.to_owned()))
    }

    fn href(&self, iri: &str) -> String {
        match self {
            Self::Site(site) => {
                format!(
                    "{site}{ONTOLOGIES}{}/#{}",
                    IriSlug::new(namespace(iri)).as_str(),
                    TermAnchor::plain(iri).as_str()
                )
            },
            Self::Pattern(pattern) => {
                let local = &iri[namespace(iri).len()..];
                pattern.replace(
                    LOCAL_NAME,
                    &url::form_urlencoded::byte_serialize(local.as_bytes())
                        .collect::<String>(),
                )
            },
        }
    }
}

/// One namespace and where its terms are documented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamespaceTarget {
    pub(crate) namespace: TermNamespace,
    pub(crate) page:      TermPage,
}

/// Every namespace a publication maps to term pages; a term takes the
/// target of its longest matching namespace.
#[derive(Clone, Debug, Default)]
pub(crate) struct NamespaceTargets(Vec<NamespaceTarget>);

impl NamespaceTargets {
    /// Add a target. Two targets for one namespace are an error.
    pub(crate) fn add(&mut self, target: NamespaceTarget) -> Result<()> {
        ensure!(
            self.0.len() < MAX_TARGETS,
            "more than {MAX_TARGETS} term namespaces"
        );
        ensure!(
            !self
                .0
                .iter()
                .any(|known| known.namespace == target.namespace),
            "term namespace {} is mapped twice",
            target.namespace.as_str()
        );
        let at = self.0.partition_point(|known| {
            known.namespace.as_str().len() >= target.namespace.as_str().len()
        });
        self.0.insert(at, target);
        Ok(())
    }

    /// The page of the term `url` names, when a namespace covers it.
    pub(crate) fn href(&self, url: &Url) -> Option<String> {
        if url.query().is_some() {
            return None;
        }
        let iri = url.as_str();
        self.0
            .iter()
            .find(|target| target.namespace.contains(iri))
            .map(|target| target.page.href(iri))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{NamespaceTarget, NamespaceTargets, TermNamespace, TermPage},
        url::Url,
    };

    fn targets() -> NamespaceTargets {
        let mut targets = NamespaceTargets::default();
        targets
            .add(NamespaceTarget {
                namespace: TermNamespace::try_new(
                    "https://spec.example.org/fibo/ontology/FND/",
                )
                .unwrap(),
                page:      TermPage::site(
                    Url::parse("https://example.github.io/fibo-fnd/").unwrap(),
                )
                .unwrap(),
            })
            .unwrap();
        targets
            .add(NamespaceTarget {
                namespace: TermNamespace::try_new(
                    "http://www.w3.org/2002/07/owl#",
                )
                .unwrap(),
                page:      TermPage::pattern(
                    "https://www.w3.org/TR/owl2-syntax/#{local}",
                )
                .unwrap(),
            })
            .unwrap();
        targets
    }

    #[test]
    fn a_sibling_site_term_leads_to_its_ontology_page_and_anchor() {
        let url = Url::parse(
            "https://spec.example.org/fibo/ontology/FND/Relations/Relations/hasName",
        )
        .unwrap();
        assert_eq!(
            targets().href(&url).unwrap(),
            "https://example.github.io/fibo-fnd/data/ontologies/\
             spec.example.org_fibo_ontology_FND_Relations_Relations/\
             #term:hasName"
        );
    }

    #[test]
    fn a_pattern_takes_the_local_name() {
        let url = Url::parse("http://www.w3.org/2002/07/owl#Class").unwrap();
        assert_eq!(
            targets().href(&url).unwrap(),
            "https://www.w3.org/TR/owl2-syntax/#Class"
        );
        let other = Url::parse("https://example.org/x").unwrap();
        assert!(targets().href(&other).is_none());
    }

    #[test]
    fn namespaces_must_end_in_a_separator_and_be_unique() {
        assert!(TermNamespace::try_new("https://example.org/core").is_err());
        assert!(TermPage::pattern("https://example.org/").is_err());
        let mut targets = targets();
        assert!(
            targets
                .add(NamespaceTarget {
                    namespace: TermNamespace::try_new(
                        "http://www.w3.org/2002/07/owl#"
                    )
                    .unwrap(),
                    page:      TermPage::pattern("https://x.example/{local}")
                        .unwrap(),
                })
                .is_err()
        );
    }
}
