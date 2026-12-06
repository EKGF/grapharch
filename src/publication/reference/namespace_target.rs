//! Where the terms of an IRI namespace are documented: one model for every
//! source of such knowledge. A registered sibling website's
//! `ga:termNamespace` adds a [`TermPage::Site`]; a registry of known
//! vocabularies adds its own [`TermPage`] kind, such as a specification URL
//! with a term-anchor pattern, to the same [`NamespaceTargets`].
use {
    crate::publication::stable_route::{IriSlug, TermAnchor, namespace},
    anyhow::{Result, ensure},
    url::Url,
};

/// Most namespaces one publication maps to term pages.
pub(crate) const MAX_TARGETS: usize = 4096;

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
    /// of the ontology named by its namespace, reached through the site's
    /// IRI resolver route, at its term anchor.
    Site(Url),
    /// A sibling standalone specification published in the same chapter.
    SiblingSpecification(String),
    /// The official specification of a known vocabulary: each term at the
    /// URL its anchor template gives (`{localName}` standing for the term's
    /// name in the namespace), else the specification itself.
    Specification { specification: Url, anchor: Option<String> },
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

    fn href(&self, iri: &str, mapped: &TermNamespace) -> String {
        match self {
            Self::Specification { specification, anchor } => {
                match (anchor, iri.strip_prefix(mapped.as_str())) {
                    (Some(template), Some(local)) => {
                        template.replace("{localName}", local)
                    },
                    _ => specification.to_string(),
                }
            },
            Self::SiblingSpecification(slug) => {
                format!(
                    "../{slug}/index.html#{}",
                    TermAnchor::plain(iri).as_str()
                )
            },
            Self::Site(site) => {
                format!(
                    "{site}{}#{}",
                    IriSlug::new(namespace(iri)).route(),
                    TermAnchor::plain(iri).as_str()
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

    /// Add a target unless its namespace is already mapped: a registered
    /// website documenting a namespace takes precedence over a vocabulary
    /// registry's official specification.
    pub(crate) fn add_unmapped(
        &mut self,
        target: NamespaceTarget,
    ) -> Result<()> {
        if self
            .0
            .iter()
            .any(|known| known.namespace == target.namespace)
        {
            return Ok(());
        }
        self.add(target)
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
            .map(|target| target.page.href(iri, &target.namespace))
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
                page:      TermPage::site(
                    Url::parse("https://owl.example/").unwrap(),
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
            "https://example.github.io/fibo-fnd/iri/\
             spec.example.org_fibo_ontology_FND_Relations_Relations/\
             #term:hasName"
        );
    }

    #[test]
    fn a_hash_namespace_names_its_ontology_page() {
        let url = Url::parse("http://www.w3.org/2002/07/owl#Class").unwrap();
        assert_eq!(
            targets().href(&url).unwrap(),
            "https://owl.example/iri/www.w3.org_2002_07_owl/#term:Class"
        );
        let other = Url::parse("https://example.org/x").unwrap();
        assert!(targets().href(&other).is_none());
    }

    #[test]
    fn a_known_vocabulary_term_leads_to_its_specification_anchor() {
        let mut targets = targets();
        let skos =
            TermNamespace::try_new("http://www.w3.org/2004/02/skos/core#")
                .unwrap();
        let specification =
            Url::parse("https://www.w3.org/TR/skos-reference/").unwrap();
        for anchor in [
            Some("https://www.w3.org/TR/skos-reference/#{localName}"),
            None,
        ] {
            let mut targets = NamespaceTargets::default();
            targets
                .add(NamespaceTarget {
                    namespace: skos.clone(),
                    page:      TermPage::Specification {
                        specification: specification.clone(),
                        anchor:        anchor.map(str::to_owned),
                    },
                })
                .unwrap();
            let url =
                Url::parse("http://www.w3.org/2004/02/skos/core#prefLabel")
                    .unwrap();
            assert_eq!(targets.href(&url).unwrap(), match anchor {
                Some(_) => "https://www.w3.org/TR/skos-reference/#prefLabel",
                None => "https://www.w3.org/TR/skos-reference/",
            });
        }
        // A registered website documenting the namespace takes precedence.
        targets
            .add_unmapped(NamespaceTarget {
                namespace: TermNamespace::try_new(
                    "http://www.w3.org/2002/07/owl#",
                )
                .unwrap(),
                page:      TermPage::Specification {
                    specification: specification.clone(),
                    anchor:        None,
                },
            })
            .unwrap();
        let class = Url::parse("http://www.w3.org/2002/07/owl#Class").unwrap();
        assert!(
            targets
                .href(&class)
                .unwrap()
                .starts_with("https://owl.example/")
        );
    }

    #[test]
    fn namespaces_must_end_in_a_separator_and_be_unique() {
        assert!(TermNamespace::try_new("https://example.org/core").is_err());
        assert!(
            TermPage::site(Url::parse("https://example.org/x").unwrap())
                .is_err()
        );
        let mut targets = targets();
        assert!(
            targets
                .add(NamespaceTarget {
                    namespace: TermNamespace::try_new(
                        "http://www.w3.org/2002/07/owl#"
                    )
                    .unwrap(),
                    page:      TermPage::site(
                        Url::parse("https://x.example/").unwrap(),
                    )
                    .unwrap(),
                })
                .is_err()
        );
    }
}
