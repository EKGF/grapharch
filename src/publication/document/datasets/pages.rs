//! Writing the Datasets pages as one generated contribution.
use {
    super::{catalog::Catalog, markdown, route::INDEX_ROUTE},
    crate::publication::{
        RDF_TYPE,
        collect::{Collector, GeneratedPage, MarkdownFile},
        dataset::{Dataset, Stage, identity},
        source_link::SourceLinks,
        term,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    anyhow::Result,
    oxrdf::{GraphName, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
};

const PROCESSOR: &str = "urn:grapharch:datasets-documentor";
const DCT: &str = "http://purl.org/dc/terms/";

/// Document every collected distribution, or nothing when there is none.
pub(crate) async fn document(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_collected_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot);
    let catalog = Catalog::read(&view).await?;
    let labels = crate::publication::document::file_labels::FileLabels::read(
        &view,
        catalog.distributions.values().map(|d| d.path.as_str()),
    )
    .await?;
    let links = SourceLinks::read(&view, &NamedNode::new(project)?).await?;
    let prefixes = crate::publication::document::namespace_bindings::NamespaceBindings::well_known()
        .read_declarations(dataset, &view)
        .await?
        .into_map();
    let mut bodies = Vec::new(); // bounded: one body per distribution and the index.
    let mut hash = Sha256::new();
    if !catalog.is_empty() {
        bodies.push(markdown::index(&catalog)?);
        for distribution in catalog.distributions.values() {
            bodies.push(markdown::detail(
                distribution,
                links.as_ref(),
                &prefixes,
            )?);
        }
    }
    for body in &bodies {
        hash.update((body.len() as u64).to_le_bytes());
        hash.update(body.as_bytes());
    }
    let revision = format!("datasets-v1:{}", hex::encode(hash.finalize()));
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            project,
            &revision,
            Stage::Document,
        )
        .await?;
    if let Err(error) = write(
        &mut stream,
        project,
        &revision,
        &catalog,
        &labels,
        bodies,
    )
    .await
    {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}

async fn write(
    stream: &mut ContributionStream,
    project: &str,
    revision: &str,
    catalog: &Catalog,
    labels: &crate::publication::document::file_labels::FileLabels,
    bodies: Vec<String>,
) -> Result<()> {
    let mut bodies = bodies.into_iter();
    let Some(index_body) = bodies.next() else {
        return Ok(())
    };
    let index = identity("datasets-index", &[project]);
    page(
        stream,
        project,
        revision,
        &index,
        "Datasets",
        INDEX_ROUTE,
        index_body,
    )
    .await?;
    fact(
        stream,
        &index,
        NamedNode::new_unchecked(RDF_TYPE),
        term("SubsectionIndexPage").into(),
    )
    .await?;
    for (distribution, body) in catalog.distributions.values().zip(bodies) {
        let id = identity("dataset-page", &[
            project,
            distribution.iri.as_str(),
        ]);
        page(
            stream,
            project,
            revision,
            &id,
            labels.label(&distribution.path),
            &distribution.route,
            body,
        )
        .await?;
        fact(
            stream,
            &id,
            term("navigationHint"),
            oxrdf::Literal::new_simple_literal(&distribution.path).into(),
        )
        .await?;
        fact(
            stream,
            &id,
            NamedNode::new_unchecked(RDF_TYPE),
            term("DatasetPage").into(),
        )
        .await?;
        fact(
            stream,
            &id,
            term("parentTopic"),
            index.clone().into(),
        )
        .await?;
        fact(
            stream,
            &id,
            NamedNode::new_unchecked(format!("{DCT}subject")),
            distribution.iri.clone().into(),
        )
        .await?;
        if let Some(modified) = &distribution.modified {
            fact(
                stream,
                &distribution.iri,
                NamedNode::new_unchecked(format!("{DCT}modified")),
                modified.clone(),
            )
            .await?;
        }
    }
    Ok(())
}

async fn page(
    stream: &mut ContributionStream,
    project: &str,
    revision: &str,
    id: &NamedNode,
    title: &str,
    route: &str,
    body: String,
) -> Result<()> {
    MarkdownFile::generated(project, PROCESSOR, GeneratedPage {
        source: id.as_str(),
        id,
        path: &format!("{route}index.md"),
        title,
        route,
        body,
        revision: revision.to_owned(),
    })?
    .produce(stream)
    .await?;
    fact(
        stream,
        id,
        term("siteSubsection"),
        term("DatasetsSubsection").into(),
    )
    .await
}

async fn fact(
    stream: &mut ContributionStream,
    subject: &NamedNode,
    predicate: NamedNode,
    object: Term,
) -> Result<()> {
    stream
        .write(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ))
        .await
}
