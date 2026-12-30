//! Capture an authored Typst diagram and its local imports.
mod inputs;
pub(crate) use grapharch_core::FLETCHER_MAX_SOURCE as MAX_SOURCE;
use {
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::diagram_bindings::output_path,
    grapharch_core::{
        Collector,
        Described,
        FLETCHER_MAX_DIAGRAMS,
        SourceIdentity,
        dataset::identity,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::{Component, Path, PathBuf},
};

pub struct FletcherFile {
    project:   String,
    processor: String,
    source:    String,
    file:      PathBuf,
    content:   PathBuf,
    output:    String,
}

impl FletcherFile {
    pub async fn configured(
        project: &str,
        processor: &NamedNode,
        source: &str,
        root: &Path,
        view: &RevisionView,
    ) -> Result<Self> {
        let root = async_fs_io::canonicalize(root).await?;
        let content =
            grapharch_core::source_discovery::discovery::content_root(
                &root,
                view,
                &NamedNode::new(project)?,
            )
            .await?;
        let output = output_path(
            &root,
            &content,
            &view.text(processor, "destination").await?,
        )?;
        self::FletcherFile::new(
            project, processor, source, &root, content, output,
        )
        .await
    }

    async fn new(
        project: &str,
        processor: &NamedNode,
        source: &str,
        root: &Path,
        content: PathBuf,
        output: String,
    ) -> Result<Self> {
        let relative = Path::new(source);
        ensure!(
            relative
                .components()
                .all(|part| matches!(part, Component::Normal(_))) &&
                relative.extension().is_some_and(|ext| ext == "typ"),
            "Fletcher source must be a project-relative .typ file"
        );
        let file = async_fs_io::canonicalize(root.join(relative))
            .await
            .with_context(|| format!("resolve Fletcher source {source}"))?;
        ensure!(
            file.starts_with(&content) &&
                async_fs_io::metadata(&file).await?.is_file(),
            "Fletcher source must be a regular file inside the project root"
        );
        Ok(Self {
            project: project.into(),
            processor: processor.as_str().into(),
            source: source.into(),
            file,
            content,
            output,
        })
    }
}

#[async_trait]
impl Collector for FletcherFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.source,
            describes: Described::File(self.file.clone().into()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let files = inputs::read(&self.content, &self.file).await?;
        let main =
            grapharch_core::page::source_path(&self.content, &self.file)?;
        let source = &files[&main];
        let mut digest = Sha256::new();
        let diagram = identity("fletcher-source", &[
            &self.project,
            &self.processor,
            &self.source,
        ]);
        let asset = identity("local-image-asset", &[
            &self.project,
            &self.output,
        ]);
        for (predicate, object) in [
            (
                NamedNode::new_unchecked(RDF_TYPE),
                Term::from(term("FletcherDiagram")),
            ),
            (
                term("body"),
                Literal::new_simple_literal(source).into(),
            ),
            (
                term("sourcePath"),
                Literal::new_simple_literal(&self.source).into(),
            ),
            (
                term("typstImageSource"),
                Literal::new_simple_literal(&main).into(),
            ),
            (
                term("route"),
                Literal::new_simple_literal(&self.output).into(),
            ),
            (term("asset"), asset.into()),
        ] {
            stream
                .write(Quad::new(
                    diagram.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        for (path, body) in files {
            let hash = hex::encode(Sha256::digest(body.as_bytes()));
            digest.update(format!("{path}\0{hash}\n"));
            if path == main {
                continue;
            }
            let input =
                identity("typst-local-input", &[diagram.as_str(), &path]);
            for (subject, predicate, value) in [
                (
                    diagram.clone(),
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/hasPart",
                    ),
                    Term::from(input.clone()),
                ),
                (
                    input.clone(),
                    term("sourcePath"),
                    Literal::new_simple_literal(path).into(),
                ),
                (
                    input.clone(),
                    term("body"),
                    Literal::new_simple_literal(body).into(),
                ),
                (
                    input,
                    term("contentDigest"),
                    Literal::new_simple_literal(hash).into(),
                ),
            ] {
                stream
                    .write(Quad::new(
                        subject,
                        predicate,
                        value,
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        }
        Ok(format!(
            "fletcher-source-v2:{}:{}",
            self.output,
            hex::encode(digest.finalize())
        ))
    }
}

pub async fn collect_requested(
    dataset: &grapharch_core::dataset::Dataset,
    writer: &grapharch_core::writer::GraphWriter,
    project: &str,
    root: &Path,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
    );
    let pattern = view.pattern(
        &format!("?asset {} ?path", term("typstImageRequest")),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?path WHERE {{ {pattern} }} ORDER BY ?path LIMIT \
             {}",
            FLETCHER_MAX_DIAGRAMS + 1
        ))
        .await?;
    let root = async_fs_io::canonicalize(root).await?;
    let processor = identity("markdown-typst-collector", &[project]);
    let mut count = 0;
    while let Some(row) = rows.next().await? {
        count += 1;
        ensure!(
            count <= FLETCHER_MAX_DIAGRAMS,
            "configured Typst diagram count exceeds {FLETCHER_MAX_DIAGRAMS}"
        );
        let Term::Literal(path) = &row["path"] else {
            anyhow::bail!("Typst image path must be a literal");
        };
        FletcherFile::new(
            project,
            &processor,
            path.value(),
            &root,
            root.clone(),
            path.value().into(),
        )
        .await?
        .collect(writer)
        .await?;
    }
    Ok(())
}
