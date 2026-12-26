//! The public address of a website under construction. Canonical links, the
//! sitemap and the social cards need it.
use {
    anyhow::{Result, ensure},
    grapharch_collectors_repository::{SiteAddressFinder, UnknownSiteAddress},
    grapharch_core::{
        dataset::Stage,
        namespace::term,
        network::Network,
        publication_url::PublicationUrl,
        site_issue::SiteIssue,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
    std::path::Path,
};

/// Where the public address of a website comes from when its sources do not
/// declare one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SiteAddress<'a> {
    /// The command line states it; a different declaration is an error.
    Stated(&'a PublicationUrl),
    /// The hosting platform or the forge may know it.
    Sought,
    /// The build publishes several websites, and one address cannot be the
    /// address of each.
    Several,
    /// The website is not published as it is, such as a preview.
    Unneeded,
}

impl SiteAddress<'_> {
    /// Give `target` its address as `ga:thisVersion`, unless its collected
    /// sources in `view` declare one. Returns the issue of a website that
    /// is built without an address; a folder in no repository needs none.
    pub(crate) async fn settle(
        self,
        source: &Path,
        network: &Network,
        view: &RevisionView,
        writer: &GraphWriter,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<Option<SiteIssue>> {
        let declared = view.optional(target, "thisVersion").await?;
        let found = match (self, declared) {
            (Self::Stated(url), Some(declared)) => {
                ensure!(
                    declared == Term::from(NamedNode::new(url.as_str())?),
                    "--site-url {url} conflicts with {target} ga:thisVersion \
                     {declared}"
                );
                return Ok(None);
            },
            (_, Some(_)) | (Self::Unneeded, None) => return Ok(None),
            (Self::Stated(url), None) => Ok(url.clone()),
            (Self::Sought, None) => {
                match SiteAddressFinder::new(network.clone())
                    .of_source(source)
                    .await
                {
                    Err(UnknownSiteAddress::NotInRepository) => {
                        return Ok(None);
                    },
                    found => found.map_err(|unknown| unknown.to_string()),
                }
            },
            (Self::Several, None) => {
                Err("the project publishes several websites".to_owned())
            },
        };
        let url = match found {
            Ok(url) => url,
            Err(reason) => {
                return Ok(Some(SiteIssue::UnknownSiteAddress { reason }));
            },
        };
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                "urn:grapharch:website-site-url",
                project.as_str(),
                "website-site-url-v1",
                Stage::Document,
            )
            .await?;
        stream
            .write(Quad::new(
                target.clone(),
                term("thisVersion"),
                NamedNode::new(url.as_str())?,
                GraphName::DefaultGraph,
            ))
            .await?;
        stream.complete().await?;
        Ok(None)
    }
}
