//! Capture an explicitly declared, self-contained Typst diagram source.
use {
    super::{Collector, SourceIdentity, diagram_bindings::output_path},
    crate::publication::{
        RDF_TYPE,
        dataset::identity,
        term,
        view::RevisionView,
        writer::ContributionStream,
    },
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::{Component, Path, PathBuf},
    tokio::io::AsyncReadExt,
};

pub(crate) const MAX_SOURCE: usize = 128 * 1024;

pub(super) struct FletcherFile {
    project:   String,
    processor: String,
    source:    String,
    file:      PathBuf,
    output:    String,
}

impl FletcherFile {
    pub(super) async fn configured(
        project: &str,
        processor: &NamedNode,
        source: &str,
        root: &Path,
        view: &RevisionView,
    ) -> Result<Self> {
        let root = tokio::fs::canonicalize(root).await?;
        let content = crate::publication::website::discovery::content_root(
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
        let relative = Path::new(source);
        ensure!(
            relative
                .components()
                .all(|part| matches!(part, Component::Normal(_))) &&
                relative.extension().is_some_and(|ext| ext == "typ"),
            "Fletcher source must be a project-relative .typ file"
        );
        let file = tokio::fs::canonicalize(root.join(relative))
            .await
            .with_context(|| format!("resolve Fletcher source {source}"))?;
        ensure!(
            file.starts_with(&root) &&
                tokio::fs::metadata(&file).await?.is_file(),
            "Fletcher source must be a regular file inside the project root"
        );
        Ok(Self {
            project: project.into(),
            processor: processor.as_str().into(),
            source: source.into(),
            file,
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
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut source = String::new();
        tokio::fs::File::open(&self.file)
            .await?
            .take((MAX_SOURCE + 1) as u64)
            .read_to_string(&mut source)
            .await?;
        ensure!(
            source.len() <= MAX_SOURCE,
            "Fletcher source exceeds 128 KiB"
        );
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
                Literal::new_simple_literal(&source).into(),
            ),
            (
                term("sourcePath"),
                Literal::new_simple_literal(&self.source).into(),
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
        Ok(format!(
            "fletcher-source-v1:{}:{}",
            self.output,
            hex::encode(Sha256::digest(source.as_bytes()))
        ))
    }
}
