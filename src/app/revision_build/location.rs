//! Deployment location of one revision build. The trusted orchestrator
//! supplies it as a build input; it is never source content. Every selected
//! target's `ga:thisVersion` derives from it and the target's
//! `ga:destination`, and so does a website's address, so a designated branch
//! publishes correctly wherever it is deployed.
use {
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::Stage,
        definitions::Renderer,
        namespace::term,
        pdf_name::{Edition, PdfName},
        publication_url::PublicationUrl,
        view::RevisionView,
        website_address::WebsiteAddress,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{GraphName, NamedNode, Quad},
};

/// Engine processor owning the derived publication versions.
pub const PROCESSOR: &str = "urn:grapharch:publication-location";

/// The URL of the output root, and the directory of each target that is not at
/// its destination beneath it.
type Deployed<'a> = (
    &'a PublicationUrl,
    &'a [(NamedNode, PublicationUrl)],
);

/// Write the derived `ga:thisVersion` of every selected target. A definition
/// that declares one itself conflicts with the deployment input.
pub(super) async fn derive(
    definitions: &RevisionView,
    project: &NamedNode,
    targets: &[NamedNode],
    deployed: Deployed<'_>,
    edition: Option<&Edition>,
    writer: &GraphWriter,
) -> Result<()> {
    let mut revision = format!("publication-location-v2:{}", deployed.0);
    for (target, directory) in deployed.1 {
        revision.push_str(&format!("\n{target} {directory}"));
    }
    let mut stream = writer
        .begin_stage(
            project.as_str(),
            PROCESSOR,
            project.as_str(),
            &revision,
            Stage::Document,
        )
        .await?;
    match write(
        definitions,
        targets,
        deployed,
        edition,
        &mut stream,
    )
    .await
    {
        Ok(()) => stream.complete().await,
        Err(error) => {
            stream.abort().await?;
            Err(error)
        },
    }
}

async fn write(
    definitions: &RevisionView,
    targets: &[NamedNode],
    deployed: Deployed<'_>,
    edition: Option<&Edition>,
    stream: &mut ContributionStream,
) -> Result<()> {
    let (publication_url, places) = deployed;
    for target in targets {
        let place = places.iter().find(|(placed, _)| placed == target);
        if let Some(declared) =
            definitions.optional(target, "thisVersion").await?
        {
            if place.is_some() {
                continue;
            }
            bail!(
                "{target} declares ga:thisVersion {declared}; a revision \
                 build derives every selected target's version from its \
                 publication URL (--publication-url) and ga:destination"
            )
        }
        let renderer = definitions.renderer(target).await?;
        let destination = definitions.text(target, "destination").await?;
        let document = if renderer == Renderer::Typst {
            Some(
                PdfName::read(definitions, target, edition)
                    .await?
                    .file_name(),
            )
        } else {
            None
        };
        let version = match place {
            Some((_, directory)) => directory.entry(document.as_deref())?,
            None => {
                publication_url
                    .this_version(&destination, document.as_deref())?
            },
        };
        // A website has an address, and not a version of a document.
        let statement = if renderer == Renderer::Website {
            WebsiteAddress::given(
                target,
                &PublicationUrl::try_new(version.as_str())?,
            )
        } else {
            Quad::new(
                target.clone(),
                term("thisVersion"),
                version,
                GraphName::DefaultGraph,
            )
        };
        stream.write(statement).await?;
    }
    Ok(())
}
