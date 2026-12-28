//! The public address of a website under construction. Canonical links, the
//! sitemap and the social cards need it.
use {
    anyhow::Result,
    grapharch_collectors_repository::{SiteAddressFinder, UnknownSiteAddress},
    grapharch_core::{
        dataset::Stage,
        network::Network,
        publication_url::PublicationUrl,
        site_issue::SiteIssue,
        website_address::WebsiteAddress,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Quad},
    std::path::Path,
};

/// Where the public address of a website comes from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SiteAddress<'a> {
    /// The command line gives it, whatever the sources state.
    Given(&'a PublicationUrl),
    /// The sources state it, else the hosting platform or the forge may know
    /// it.
    Sought,
    /// The build publishes several websites, and one address cannot be the
    /// address of each: the sources state it, or nothing does.
    Several,
    /// The website is not published as it is, such as a preview.
    Unneeded,
}

/// What a build adds to the address that its sources state.
#[derive(Clone, Debug, Default)]
pub(crate) struct SettledAddress {
    given:  Option<PublicationUrl>,
    /// Found, because nothing states one.
    found:  Option<PublicationUrl>,
    // bounded: one.
    issues: Vec<SiteIssue>,
}

impl SiteAddress<'_> {
    /// The address of a website whose sources state one with a property that
    /// does not count. The build does not look for another, which could differ
    /// from the one that the author means.
    pub(crate) fn of_misplaced(self) -> Self {
        match self {
            Self::Given(url) => Self::Given(url),
            Self::Sought | Self::Several | Self::Unneeded => Self::Unneeded,
        }
    }

    /// Decide the address of a website of `source`, whose definitions state
    /// `stated`. The only place that decides between the two and what the
    /// build can find. A website of a folder in no repository needs none.
    pub(crate) async fn settle(
        self,
        source: &Path,
        network: &Network,
        stated: Option<&PublicationUrl>,
    ) -> SettledAddress {
        let mut settled = SettledAddress::default();
        let reason = match (self, stated) {
            (Self::Given(url), _) => {
                settled.given = Some(url.clone());
                return settled;
            },
            (_, Some(_)) | (Self::Unneeded, None) => return settled,
            (Self::Sought, None) => {
                match SiteAddressFinder::new(network.clone())
                    .of_source(source)
                    .await
                {
                    Ok(url) => {
                        settled.found = Some(url);
                        return settled;
                    },
                    Err(UnknownSiteAddress::NotInRepository) => return settled,
                    Err(unknown) => unknown.to_string(),
                }
            },
            (Self::Several, None) => {
                "the project publishes several websites".to_owned()
            },
        };
        settled
            .issues
            .push(SiteIssue::UnknownSiteAddress { reason });
        settled
    }
}

impl SettledAddress {
    /// The address that counts instead of a stated one, or without one.
    pub(crate) fn used(&self) -> Option<&PublicationUrl> {
        self.given.as_ref().or(self.found.as_ref())
    }

    pub(crate) fn issues(&self) -> &[SiteIssue] { &self.issues }

    /// The statements about `target` that its sources do not make.
    pub(crate) fn quads(&self, target: &NamedNode) -> Vec<Quad> {
        let given = self.given.as_ref();
        let found = self.found.as_ref();
        given
            .map(|url| WebsiteAddress::given(target, url))
            .into_iter()
            .chain(found.map(|url| WebsiteAddress::statement(target, url)))
            .collect() // bounded: two.
    }

    /// Add the address of `target` to the graph of `project`.
    pub(crate) async fn write(
        &self,
        writer: &GraphWriter,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<()> {
        let quads = self.quads(target);
        if quads.is_empty() {
            return Ok(());
        }
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                "urn:grapharch:website-site-url",
                project.as_str(),
                "website-site-url-v1",
                Stage::Document,
            )
            .await?;
        for quad in quads {
            stream.write(quad).await?;
        }
        stream.complete().await
    }
}
