//! Native semantic showcases use the same reusable documentors as library
//! users.
use {
    anyhow::{Result, ensure},
    grapharch_collectors_git::checkouts::Checkouts,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        collect_all,
        dataset::{Dataset, Stage, identity},
        documentor::Documentor,
        namespace::term,
        resolved_plan::ResolvedPlan,
        source_file::SourceRoot,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentors_use_cases::UseCaseDocumentor,
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::{path::Path, sync::Arc},
};
pub async fn skos(
    source: &Path,
    network: &grapharch_core::network::Network,
) -> Result<(Dataset, Vec<ResolvedPlan>)> {
    let sources = source.join("sources");
    let built = super::ontology_family::collect_from(
        Dataset::memory()?.with_network(network.clone()),
        super::ontology_family::FamilySource::Directory(&sources),
        &source.join("project.ttl"),
        "urn:skos:project",
        "urn:skos:specification",
        4,
    )
    .await?;
    Ok((built.dataset, vec![built.plan]))
}
pub async fn use_cases(source: &Path) -> Result<(Dataset, Vec<ResolvedPlan>)> {
    let project = "urn:use-cases:project";
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
    let writer = writer.identifying(Arc::new(
        Checkouts::of(&NamedNode::new(project)?, source).await?,
    ));
    let result = async {
        let names = SourceRoot::enclosing(source).await?;
        let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: exactly two authored fixture inputs.
        for file in ["project.ttl", "use-cases.ttl"] {
            work.push(Arc::new(RdfFile::new(
                project,
                identity("use-case-showcase-collector", &[file]).as_str(),
                names.file(source.join(file)),
            )?));
        }
        collect_all(work, &writer, 2).await?;
        let snapshot = dataset.snapshot_collected_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let documentor =
            UseCaseDocumentor::new(dataset.clone(), snapshot.clone(), project)?;
        documentor.document(&writer).await?;
        let subjects = documentor.subjects().await?;
        ensure!(
            !subjects.is_empty(),
            "use-case showcase requires explicit EKGF UseCase instances"
        );
        let mut stream = writer
            .begin_stage(
                project,
                "urn:use-cases:bindings",
                project,
                &format!("bindings-v1:{snapshot}"),
                Stage::Document,
            )
            .await?;
        let profile = NamedNode::new("urn:use-cases:profile")?;
        let scope = NamedNode::new("urn:use-cases:scope")?;
        for (order, subject) in subjects.iter().enumerate() {
            let component = identity("use-case-component", &[subject.as_str()]);
            let placement = identity("use-case-placement", &[subject.as_str()]);
            let title = view
                .optional_by(
                    subject,
                    &NamedNode::new_unchecked(
                        "http://www.w3.org/2000/01/rdf-schema#label",
                    ),
                )
                .await?
                .ok_or_else(|| anyhow::anyhow!("use case lacks a title"))?;
            for quad in [
                Quad::new(
                    scope.clone(),
                    term("include"),
                    subject.clone(),
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    profile.clone(),
                    term("placement"),
                    placement.clone(),
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    placement.clone(),
                    NamedNode::new_unchecked(
                        grapharch_core::namespace::RDF_TYPE,
                    ),
                    term("Placement"),
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    placement.clone(),
                    term("component"),
                    component.clone(),
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    placement,
                    term("order"),
                    Literal::from(order as u32),
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    component.clone(),
                    NamedNode::new_unchecked(
                        grapharch_core::namespace::RDF_TYPE,
                    ),
                    term("Component"),
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    component.clone(),
                    NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
                    title,
                    GraphName::DefaultGraph,
                ),
                Quad::new(
                    component,
                    term("fragment"),
                    documentor.fragment_id(subject),
                    GraphName::DefaultGraph,
                ),
            ] {
                stream.write(quad).await?;
            }
        }
        stream.complete().await?;
        let revision =
            Assembler::new(dataset.clone()).assemble(project).await?;
        let mut plans = Vec::new(); // bounded: the two fixture targets.
        for target in ["urn:use-cases:website", "urn:use-cases:pdf"] {
            plans.push(
                TargetPlanner::new(dataset.clone(), revision.clone())
                    .resolve(project, &NamedNode::new(target)?, &writer)
                    .await?,
            );
        }
        Ok::<_, anyhow::Error>(plans)
    }
    .await;
    drop(writer);
    worker.await??;
    Ok((dataset, result?))
}
