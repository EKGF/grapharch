//! Where the terms of an IRI namespace are documented: one model for every
//! source of such knowledge. A registered sibling website's
//! `ga:termNamespace` adds a `TermPage::Site`; a registry of known
//! vocabularies adds its own `TermPage` kind, such as a specification URL
//! with a term-anchor pattern, to the same `NamespaceTargets`.
use {
    crate::stable_route::{IriSlug, TermAnchor, namespace},
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::{collections::HashMap, sync::Arc},
    url::Url,
};

/// Most namespaces one publication maps to term pages.
pub(crate) const MAX_TARGETS: usize = 4096;
/// Most terms one publication maps to pages of its own website. A term
/// beyond them takes the target of its namespace.
const MAX_TERMS: usize = crate::family_limits::FAMILY_RESOURCES;
/// Where a specification is on its website, which its relative links start
/// from.
const SPECIFICATION_PLACE: &str = "spec/_/";

/// An IRI prefix whose terms share one place of documentation: an absolute
/// `http(s)` IRI ending in `/` or `#`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TermNamespace(String);

impl TermNamespace {
    pub fn try_new(value: &str) -> Result<Self> {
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
pub enum TermPage {
    /// A GraphArch website at this directory URL: each term is on the page
    /// of the ontology named by its namespace, reached through the site's
    /// IRI resolver route, at its term anchor.
    Site(Url),
    /// A sibling standalone specification published in the same chapter.
    SiblingSpecification(String),
    /// Another page of the website that publishes the specification, at this
    /// route.
    WebsitePage(String),
    /// The official specification of a known vocabulary: each term at the
    /// URL its anchor template gives (`{localName}` standing for the term's
    /// name in the namespace), else the specification itself.
    Specification { specification: Url, anchor: Option<String> },
}

impl TermPage {
    /// A directory URL of a GraphArch website.
    pub fn site(url: Url) -> Result<Self> {
        ensure!(
            matches!(url.scheme(), "http" | "https") &&
                url.path().ends_with('/') &&
                url.query().is_none() &&
                url.fragment().is_none(),
            "term page site {url} must be an HTTP(S) directory URL"
        );
        Ok(Self::Site(url))
    }

    fn href(&self, iri: &str, mapped: &str) -> String {
        match self {
            Self::Specification { specification, anchor } => {
                match (anchor, iri.strip_prefix(mapped)) {
                    (Some(template), Some(local)) => {
                        template.replace("{localName}", local).replace(
                            "{localNameInLowerCase}",
                            &local.to_lowercase(),
                        )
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
            Self::WebsitePage(route) => {
                format!(
                    "../../{route}#{}",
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
pub struct NamespaceTarget {
    pub namespace: TermNamespace,
    pub page:      TermPage,
}

/// What reads a link to a term.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkMedium {
    /// A page of the specification on its website.
    Page,
    /// A document apart from the website, such as a PDF, where a link
    /// relative to the website leads nowhere.
    Document,
}

/// Where a link to a mapped term leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermLink {
    To(String),
    /// The term has a page, whose address the medium cannot state.
    Unreachable,
}

/// Every namespace a publication maps to term pages; a term takes the
/// target of its longest matching namespace, unless the website itself
/// documents it.
#[derive(Clone, Debug, Default)]
pub struct NamespaceTargets {
    namespaces: Vec<NamespaceTarget>,
    /// The terms that pages of the website itself document.
    // bounded: MAX_TERMS.
    terms: HashMap<String, Arc<TermPage>>,
    /// The public address of the website itself.
    website:    Option<Url>,
}

impl NamespaceTargets {
    /// Add a target. Two targets for one namespace are an error.
    pub fn add(&mut self, target: NamespaceTarget) -> Result<()> {
        ensure!(
            self.namespaces.len() < MAX_TARGETS,
            "more than {MAX_TARGETS} term namespaces"
        );
        ensure!(
            !self
                .namespaces
                .iter()
                .any(|known| known.namespace == target.namespace),
            "term namespace {} is mapped twice",
            target.namespace.as_str()
        );
        let at = self.namespaces.partition_point(|known| {
            known.namespace.as_str().len() >= target.namespace.as_str().len()
        });
        self.namespaces.insert(at, target);
        Ok(())
    }

    /// Add a target unless its namespace is already mapped: a registered
    /// website documenting a namespace takes precedence over a vocabulary
    /// registry's official specification.
    pub fn add_unmapped(&mut self, target: NamespaceTarget) -> Result<()> {
        if self
            .namespaces
            .iter()
            .any(|known| known.namespace == target.namespace)
        {
            return Ok(());
        }
        self.add(target)
    }

    /// Map `terms` to `page` of the website itself; a term already mapped
    /// keeps its page.
    pub fn add_terms(
        &mut self,
        page: TermPage,
        terms: impl IntoIterator<Item = NamedNode>,
    ) {
        let page = Arc::new(page);
        for term in terms {
            if self.terms.len() >= MAX_TERMS {
                break;
            }
            self.terms
                .entry(term.into_string())
                .or_insert_with(|| page.clone());
        }
    }

    /// The website itself is published at `address`.
    pub fn with_website(mut self, address: Url) -> Self {
        self.website = Some(address);
        self
    }

    /// The page of the term `url` names, when its page is known.
    pub fn href(&self, url: &Url) -> Option<String> {
        self.page(url).map(|(page, namespace)| {
            page.href(url.as_str(), namespace.unwrap_or(""))
        })
    }

    /// Whether the page of the term `iri` names is known.
    pub fn covers(&self, iri: &NamedNode) -> bool {
        Url::parse(iri.as_str()).is_ok_and(|url| self.page(&url).is_some())
    }

    /// The link that `medium` has to the term `url` names, when its page is
    /// known.
    pub fn link(&self, url: &Url, medium: LinkMedium) -> Option<TermLink> {
        let href = self.href(url)?;
        // Only a link to the website itself is relative.
        if medium == LinkMedium::Page || Url::parse(&href).is_ok() {
            return Some(TermLink::To(href));
        }
        Some(
            self.website
                .as_ref()
                .and_then(|website| website.join(SPECIFICATION_PLACE).ok())
                .and_then(|place| place.join(&href).ok())
                .map_or(TermLink::Unreachable, |url| {
                    TermLink::To(url.into())
                }),
        )
    }

    fn page(&self, url: &Url) -> Option<(&TermPage, Option<&str>)> {
        if url.query().is_some() {
            return None;
        }
        let iri = url.as_str();
        if let Some(page) = self.terms.get(iri) {
            return Some((page, None));
        }
        self.namespaces
            .iter()
            .find(|target| target.namespace.contains(iri))
            .map(|target| (&target.page, Some(target.namespace.as_str())))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{
            LinkMedium,
            NamespaceTarget,
            NamespaceTargets,
            TermLink,
            TermNamespace,
            TermPage,
        },
        oxrdf::NamedNode,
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
        for (anchor, href) in [
            (
                Some("https://www.w3.org/TR/skos-reference/#{localName}"),
                "https://www.w3.org/TR/skos-reference/#prefLabel",
            ),
            (
                Some("https://www.w3.org/TR/x/#ch_{localNameInLowerCase}"),
                "https://www.w3.org/TR/x/#ch_preflabel",
            ),
            (None, "https://www.w3.org/TR/skos-reference/"),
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
            assert_eq!(targets.href(&url).unwrap(), href);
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
    fn a_term_of_the_website_itself_leads_to_its_page_in_every_medium() {
        let iri = "https://spec.example.org/fibo/ontology/FND/Quay";
        let url = Url::parse(iri).unwrap();
        let mut targets = targets();
        targets.add_terms(
            TermPage::SiblingSpecification("quays".to_owned()),
            [NamedNode::new_unchecked(iri)],
        );
        // The first page keeps the term.
        targets.add_terms(TermPage::WebsitePage("iri/fnd/".to_owned()), [
            NamedNode::new_unchecked(iri),
            NamedNode::new_unchecked("https://harbour.example/note"),
        ]);
        let to = |href: &str| Some(TermLink::To(href.to_owned()));
        assert_eq!(
            targets.link(&url, LinkMedium::Page),
            to("../quays/index.html#term:Quay")
        );
        // Without the website's address, a PDF cannot lead to its pages.
        assert_eq!(
            targets.link(&url, LinkMedium::Document),
            Some(TermLink::Unreachable)
        );
        let targets = targets
            .with_website(Url::parse("https://harbour.example/docs/").unwrap());
        assert_eq!(
            targets.link(&url, LinkMedium::Document),
            to("https://harbour.example/docs/spec/quays/index.html#term:Quay")
        );
        let note = Url::parse("https://harbour.example/note").unwrap();
        assert_eq!(
            targets.link(&note, LinkMedium::Page),
            to("../../iri/fnd/#term:note")
        );
        assert_eq!(
            targets.link(&note, LinkMedium::Document),
            to("https://harbour.example/docs/iri/fnd/#term:note")
        );
        let other = Url::parse("https://harbour.example/other").unwrap();
        assert_eq!(targets.link(&other, LinkMedium::Page), None);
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
