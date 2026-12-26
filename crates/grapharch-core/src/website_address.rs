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
        view::RevisionView,
    },
    anyhow::{Context, Result, bail},
    oxrdf::{GraphName, NamedNode, Quad, Term},
};

const GIVEN: &str = "givenPublicationUrl";

/// The addresses of one website.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebsiteAddress {
    canonical: Option<PublicationUrl>,
    /// Other addresses that a link into the website may have.
    // bounded: given with the build, stated on the target, on the project,
    // and `FORMERLY`.
    others: Vec<PublicationUrl>,
}

impl WebsiteAddress {
    /// Where a website target stated its address before `ga:publicationUrl`
    /// did, and where its latest version did.
    ///
    /// Temporary. Remove both, with [`Self::formerly_stated_by`] and their
    /// uses, and report `misplaced-website-address` instead, once the eleven
    /// websites that are built with GraphArch and still use them are published
    /// with `ga:publicationUrl`.
    pub const FORMERLY: [&str; 2] = ["thisVersion", "latestVersion"];
    /// The property that states the address of a website.
    pub const STATED: &str = "publicationUrl";

    /// The addresses of the website `target` of `project`.
    pub async fn read(
        view: &RevisionView,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<Self> {
        let [this, latest] = Self::FORMERLY;
        let mut addresses = Self::default();
        for (subject, property) in [
            (target, GIVEN),
            (target, Self::STATED),
            (project, Self::STATED),
            (target, this),
            (target, latest),
        ] {
            let Some(address) = Self::value(view, subject, property).await?
            else {
                continue;
            };
            // The latest version alone was never the address of a build.
            if addresses.canonical.is_none() && property != latest {
                addresses.canonical = Some(address);
            } else if addresses.iter().all(|known| *known != address) {
                addresses.others.push(address);
            }
        }
        Ok(addresses)
    }

    /// The address that `subject`, a website target, project or site
    /// overlay, states itself.
    pub async fn stated_by(
        view: &RevisionView,
        subject: &NamedNode,
    ) -> Result<Option<PublicationUrl>> {
        Self::value(view, subject, Self::STATED).await
    }

    /// The address that the website target `subject` states with one of
    /// [`Self::FORMERLY`].
    pub async fn formerly_stated_by(
        view: &RevisionView,
        subject: &NamedNode,
    ) -> Result<Option<PublicationUrl>> {
        for property in Self::FORMERLY {
            if let Some(address) = Self::value(view, subject, property).await? {
                return Ok(Some(address));
            }
        }
        Ok(None)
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
    pub fn canonical(&self) -> Option<&PublicationUrl> {
        self.canonical.as_ref()
    }

    /// Every address of the website, the canonical one first.
    pub fn iter(&self) -> impl Iterator<Item = &PublicationUrl> {
        self.canonical.iter().chain(&self.others)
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
}
