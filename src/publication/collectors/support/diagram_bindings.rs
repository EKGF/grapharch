//! Shared image identities for explicitly configured diagram sources.
use {
    crate::publication::core::{
        collector_kind::CollectorKind,
        dataset::identity,
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::{
        collections::BTreeMap,
        path::{Component, Path},
        sync::Arc,
    },
};

pub(in crate::publication::collectors) fn output_path(
    root: &Path,
    content: &Path,
    destination: &str,
) -> Result<String> {
    let path = Path::new(destination);
    ensure!(
        !destination.is_empty() &&
            path.components().all(|p| matches!(p, Component::Normal(_))) &&
            path.extension().is_some_and(|ext| ext == "svg"),
        "Diagram destination must be a safe project-relative .svg path"
    );
    let absolute = root.join(path);
    crate::publication::core::page::source_path(content, &absolute)
}
/// Predeclare bounded generated image identities before Markdown requests are
/// collected.
pub async fn bindings(
    view: &RevisionView,
    project: &str,
    project_root: &Path,
    content_root: &Path,
) -> Result<Arc<BTreeMap<String, NamedNode>>> {
    let mut rows = view.objects(&NamedNode::new(project)?, "collector").await?;
    let mut result = BTreeMap::new(); // bounded: at most 32 explicitly configured collectors.
    let mut count = 0;
    while let Some(row) = rows.next().await? {
        count += 1;
        ensure!(
            count <= 32,
            "configured sources exceed 32-source budget"
        );
        let Term::NamedNode(processor) = &row["value"] else {
            anyhow::bail!("collector must be an IRI");
        };
        let kind = CollectorKind::from_node(
            &view.node(processor, "collectorType").await?,
        )?;
        if !matches!(
            kind,
            CollectorKind::PlantUmlFile | CollectorKind::FletcherFile
        ) {
            continue;
        }
        let destination = output_path(
            project_root,
            content_root,
            &view.text(processor, "destination").await?,
        )?;
        let mut destinations = vec![destination]; // bounded: two renditions.
        if kind == CollectorKind::PlantUmlFile &&
            let Some(Term::Literal(dark)) =
                view.optional(processor, "darkDestination").await?
        {
            destinations.push(output_path(
                project_root,
                content_root,
                dark.value(),
            )?);
        }
        for destination in destinations {
            let asset = identity("local-image-asset", &[project, &destination]);
            ensure!(
                result.insert(destination, asset).is_none(),
                "Diagram outputs collide"
            );
        }
    }
    Ok(Arc::new(result))
}
