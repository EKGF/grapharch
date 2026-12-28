//! The public address of a website: where a build of it is published.
//!
//! `ga:publicationUrl` states it on the website target or on the project.
//! An address given with the build (`--site-url` or `--publication-url`)
//! takes precedence for that build, without changing what the project states.
//! The addresses are metadata: canonical links, Open Graph and the sitemap.
use {
    crate::{
        namespace::term,
        publication_url::PublicationUrl,
        site_issue::SiteIssue,
        view::RevisionView,
    },
    anyhow::{Context, Result, bail},
    oxrdf::{GraphName, NamedNode, Quad, Term},
};

const GIVEN: &str = "givenPublicationUrl";
/// Properties of a specification that stated a website's address before
/// `ga:publicationUrl` did.
const SPECIFICATION_ONLY: [&str; 2] = ["thisVersion", "latestVersion"];

/// The addresses of one website, the one that this build uses first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebsiteAddress(
    // bounded: given with the build, stated on the target, on the project.
    Vec<PublicationUrl>,
);

impl WebsiteAddress {
    /// The property that states the address of a website.
    pub const STATED: &str = "publicationUrl";

    /// The addresses of the website `target` of `project`.
    pub async fn read(
        view: &RevisionView,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<Self> {
        let mut addresses = Vec::new();
        for (subject, property) in [
            (target, GIVEN),
            (target, Self::STATED),
            (project, Self::STATED),
        ] {
            if let Some(address) = Self::value(view, subject, property).await? &&
                !addresses.contains(&address)
            {
                addresses.push(address);
            }
        }
        Ok(Self(addresses))
    }

    /// The address that `subject`, a website target, project or site
    /// overlay, states itself.
    pub async fn stated_by(
        view: &RevisionView,
        subject: &NamedNode,
    ) -> Result<Option<PublicationUrl>> {
        Self::value(view, subject, Self::STATED).await
    }

    async fn value(
        view: &RevisionView,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<PublicationUrl>> {
        match view.optional(subject, property).await? {
            None => Ok(None),
            Some(Term::NamedNode(url)) => {
                PublicationUrl::try_new(url.as_str())
                    .with_context(|| format!("{subject} ga:{property}"))
                    .map(Some)
            },
            Some(other) => {
                bail!("{subject} ga:{property} must be an IRI, not {other}")
            },
        }
    }

    /// The address that this build publishes the website at.
    pub fn canonical(&self) -> Option<&PublicationUrl> { self.0.first() }

    /// Every address of the website, the canonical one first.
    pub fn iter(&self) -> impl Iterator<Item = &PublicationUrl> {
        self.0.iter()
    }

    /// The statement that `target` is published at `address`.
    pub fn statement(target: &NamedNode, address: &PublicationUrl) -> Quad {
        Self::quad(target, Self::STATED, address)
    }

    /// The statement that this build was told to publish `target` at
    /// `address`, whatever the project states.
    pub fn given(target: &NamedNode, address: &PublicationUrl) -> Quad {
        Self::quad(target, GIVEN, address)
    }

    fn quad(
        target: &NamedNode,
        property: &str,
        address: &PublicationUrl,
    ) -> Quad {
        Quad::new(
            target.clone(),
            term(property),
            NamedNode::from(address),
            GraphName::DefaultGraph,
        )
    }

    /// One issue for each property of a specification that the website
    /// `target` states its address with.
    pub async fn misplaced(
        view: &RevisionView,
        target: &NamedNode,
    ) -> Result<Vec<SiteIssue>> {
        let mut issues = Vec::new(); // bounded: SPECIFICATION_ONLY.
        for property in SPECIFICATION_ONLY {
            if let Some(value) = view.optional(target, property).await? {
                issues.push(SiteIssue::MisplacedWebsiteAddress {
                    target: target.clone(),
                    property,
                    value: value.to_string(),
                });
            }
        }
        Ok(issues)
    }
}
