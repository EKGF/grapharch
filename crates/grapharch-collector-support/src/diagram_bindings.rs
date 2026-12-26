//! Shared image identities for explicitly configured diagram sources.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        CollectorUse,
        collector_kind::CollectorKind,
        dataset::identity,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::BTreeMap,
        path::{Component, Path},
        sync::Arc,
    },
};

pub fn output_path(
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
    grapharch_core::page::source_path(content, &absolute)
}
/// Predeclare bounded generated image identities before Markdown requests are
/// collected.
pub async fn bindings(
    view: &RevisionView,
    project: &str,
    project_root: &Path,
    content_root: &Path,
) -> Result<Arc<BTreeMap<String, NamedNode>>> {
    let uses =
        CollectorUse::configured(view, &NamedNode::new(project)?).await?;
    let mut result = BTreeMap::new(); // bounded: two renditions per use.
    for CollectorUse { processor, kind } in &uses {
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
        if *kind == CollectorKind::PlantUmlFile &&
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
