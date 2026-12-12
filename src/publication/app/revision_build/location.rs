//! Deployment location of one revision build. The trusted orchestrator
//! supplies it as a build input; it is never source content. Every selected
//! target's `ga:thisVersion` derives from it and the target's
//! `ga:destination`, so a designated branch publishes correctly wherever it is
//! deployed.
use {
    crate::publication::core::{
        dataset::Stage,
        definitions::Renderer,
        namespace::term,
        pdf_name::{Edition, PdfName},
        publication_url::PublicationUrl,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    anyhow::{Result, bail},
    oxrdf::{GraphName, NamedNode, Quad},
};

/// Engine processor owning the derived publication versions.
pub const PROCESSOR: &str = "urn:grapharch:publication-location";
/// Write the derived `ga:thisVersion` of every selected target. A definition
/// that declares one itself conflicts with the deployment input.
pub(super) async fn derive(
    definitions: &RevisionView,
    project: &NamedNode,
    targets: &[NamedNode],
    publication_url: &PublicationUrl,
    edition: Option<&Edition>,
    writer: &GraphWriter,
) -> Result<()> {
    let mut stream = writer
        .begin_stage(
            project.as_str(),
            PROCESSOR,
            project.as_str(),
            &format!("publication-location-v1:{publication_url}"),
            Stage::Document,
        )
        .await?;
    match write(
        definitions,
        targets,
        publication_url,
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
    publication_url: &PublicationUrl,
    edition: Option<&Edition>,
    stream: &mut ContributionStream,
) -> Result<()> {
    for target in targets {
        if let Some(declared) =
            definitions.optional(target, "thisVersion").await?
        {
            bail!(
                "{target} declares ga:thisVersion {declared}; a revision \
                 build derives every selected target's version from its \
                 publication URL (--publication-url) and ga:destination"
            )
        }
        let destination = definitions.text(target, "destination").await?;
        let document = if definitions.renderer(target).await? == Renderer::Typst
        {
            Some(
                PdfName::read(definitions, target, edition)
                    .await?
                    .file_name(),
            )
        } else {
            None
        };
        let version =
            publication_url.this_version(&destination, document.as_deref())?;
        stream
            .write(Quad::new(
                target.clone(),
                term("thisVersion"),
                version,
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    Ok(())
}
