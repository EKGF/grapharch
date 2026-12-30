//! Document retained Fletcher source into a validated, publication-ready SVG.
mod engine;
mod fonts;

use {
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        FLETCHER_MAX_DIAGRAMS,
        FLETCHER_MAX_SOURCE as MAX_SOURCE,
        ImageAsset,
        dataset::{Dataset, Stage, identity},
        documentor::Documentor,
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Compiles the Fletcher diagrams of a project into retained SVG.
pub struct FletcherDocumentor<'a> {
    dataset:  &'a Dataset,
    project:  &'a str,
    packages: Option<&'a Path>,
}

impl<'a> FletcherDocumentor<'a> {
    /// Document the diagrams of `project` with the configured package cache.
    pub fn new(dataset: &'a Dataset, project: &'a str) -> Self {
        Self { dataset, project, packages: None }
    }

    /// Use another Typst package directory.
    pub fn with_packages(mut self, packages: &'a Path) -> Self {
        self.packages = Some(packages);
        self
    }
}

#[async_trait]
impl Documentor for FletcherDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, project, packages } = *self;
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
                "SELECT DISTINCT ?diagram WHERE {{ {pattern} }} LIMIT {}",
                FLETCHER_MAX_DIAGRAMS + 1
            ))
            .await?;
        let mut targets = BTreeSet::new(); // bounded: FLETCHER_MAX_DIAGRAMS.
        let mut assets = None;
        let processor = identity("fletcher-documentor", &[project]);
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(diagram) = &row["diagram"] else {
                anyhow::bail!("Fletcher diagram must be an IRI");
            };
            let route = view.text(diagram, "route").await?;
            ensure!(
                targets.len() < FLETCHER_MAX_DIAGRAMS &&
                    targets.insert(route.clone()),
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
                    let root = packages.map(Path::to_path_buf).or_else(|| {
                        std::env::var_os("GRAPHARCH_TYPST_PACKAGES")
                            .map(PathBuf::from)
                    });
                    let fonts = std::env::var_os("GRAPHARCH_TYPST_FONTS")
                        .map(PathBuf::from);
                    Arc::clone(
                        assets.insert(Arc::new(
                            engine::Assets::load(
                                root.as_deref(),
                                fonts.as_deref(),
                            )
                            .await?,
                        )),
                    )
                },
            };
            let main = view.text(diagram, "typstImageSource").await?;
            let mut input_rows = view
                .objects_by(
                    diagram,
                    &NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/hasPart",
                    ),
                )
                .await?;
            let mut inputs = BTreeMap::new(); // bounded: 31 retained local imports and 128 KiB including the main file.
            let mut total = code.len();
            while let Some(row) = input_rows.next().await? {
                let Term::NamedNode(input) = &row["value"] else {
                    anyhow::bail!("Typst local input must be an IRI");
                };
                let path = view.text(input, "sourcePath").await?;
                let body = view.text(input, "body").await?;
                total += body.len();
                ensure!(
                    inputs.len() < 31 &&
                        total <= MAX_SOURCE &&
                        path != main &&
                        !inputs.contains_key(&path),
                    "invalid or oversized retained Typst inputs"
                );
                let digest = hex::encode(Sha256::digest(body.as_bytes()));
                ensure!(
                    digest == view.text(input, "contentDigest").await?,
                    "Typst local input digest mismatch: {path}"
                );
                inputs.insert(path, body);
            }
            let mut digest = Sha256::new();
            digest.update(format!(
                "{main}\0{}\n",
                hex::encode(Sha256::digest(code.as_bytes()))
            ));
            for (path, input) in &inputs {
                digest.update(format!(
                    "{path}\0{}\n",
                    hex::encode(Sha256::digest(input.as_bytes()))
                ));
            }
            let provenance = format!(
                "{}; sources sha256:{}",
                compiler.provenance,
                hex::encode(digest.finalize())
            );
            let revision = format!("fletcher-svg-v2:{provenance}");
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
            let svg = tokio::task::spawn_blocking(move || {
                engine::svg(&compiler, &main, &code, &inputs)
            })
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
}

#[cfg(test)]
mod tests;
