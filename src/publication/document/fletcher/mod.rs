//! Document retained Fletcher source into a validated, publication-ready SVG.
mod engine;

use {
    crate::publication::{
        collect::{ImageAsset, fletcher::MAX_SOURCE},
        dataset::{Dataset, Stage, identity},
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Context, Result, ensure},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{collections::BTreeSet, path::Path, sync::Arc},
};

pub(crate) async fn document(
    dataset: &Dataset,
    project: &str,
    writer: &GraphWriter,
) -> Result<()> {
    document_with(dataset, project, writer, None).await
}

async fn document_with(
    dataset: &Dataset,
    project: &str,
    writer: &GraphWriter,
    packages: Option<&Path>,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
    );
    let pattern = view.pattern(
        &format!("?diagram a {}", term("FletcherDiagram")),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?diagram WHERE {{ {pattern} }} LIMIT 33"
        ))
        .await?;
    let mut targets = BTreeSet::new(); // bounded: 32 configured collectors.
    let mut assets = None;
    let processor = identity("fletcher-documentor", &[project]);
    while let Some(row) = rows.next().await? {
        let Term::NamedNode(diagram) = &row["diagram"] else {
            anyhow::bail!("Fletcher diagram must be an IRI");
        };
        let route = view.text(diagram, "route").await?;
        ensure!(
            targets.len() < 32 && targets.insert(route.clone()),
            "Fletcher source budget exceeded or outputs collide"
        );
        let code = view.text(diagram, "body").await?;
        ensure!(
            code.len() <= MAX_SOURCE,
            "retained Fletcher source exceeds 128 KiB"
        );
        let source_path = view.text(diagram, "sourcePath").await?;
        let asset = view.node(diagram, "asset").await?;
        ensure!(
            asset == identity("local-image-asset", &[project, &route]),
            "invalid Fletcher asset identity"
        );
        let compiler = match &assets {
            Some(assets) => Arc::clone(assets),
            None => {
                let root = packages
                    .map(Path::to_path_buf)
                    .or_else(|| {
                        std::env::var_os("GRAPHARCH_TYPST_PACKAGES")
                            .map(Into::into)
                    })
                    .context(
                        "set GRAPHARCH_TYPST_PACKAGES to the directory \
                         containing the installed preview Typst packages",
                    )?;
                Arc::clone(
                    assets.insert(Arc::new(engine::Assets::load(&root).await?)),
                )
            },
        };
        let provenance = compiler.provenance.clone();
        let revision = format!(
            "fletcher-svg-v1:{provenance}:{}",
            hex::encode(Sha256::digest(code.as_bytes()))
        );
        if dataset
            .is_current(
                Stage::Document,
                project,
                processor.as_str(),
                &route,
                &revision,
            )
            .await?
        {
            continue;
        }
        let svg =
            tokio::task::spawn_blocking(move || engine::svg(&compiler, &code))
                .await?
                .with_context(|| {
                    format!("render Fletcher diagram {source_path}")
                })?;
        let mut stream = writer
            .begin_stage(
                project,
                processor.as_str(),
                &route,
                &revision,
                Stage::Document,
            )
            .await?;
        let result = async {
            ImageAsset {
                project,
                processor: processor.as_str(),
                source: &route,
                id: &asset,
            }
            .write(&svg, "image/svg+xml", &mut stream)
            .await?;
            stream
                .write(Quad::new(
                    asset,
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/provenance",
                    ),
                    Literal::new_simple_literal(provenance),
                    GraphName::DefaultGraph,
                ))
                .await
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
