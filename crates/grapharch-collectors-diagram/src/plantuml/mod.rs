//! One explicit PlantUML source, its local include closure, and its SVG
//! identity.
mod dark;
mod rendition;
mod source;
use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::diagram_bindings::output_path,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        view::RevisionView,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, Term},
    sha2::{Digest, Sha256},
    std::path::{Component, Path, PathBuf},
};

/// A specialized source collector; rendering is a separate pinned-KG document
/// stage.
pub struct PlantUmlFile {
    project:   String,
    processor: String,
    root:      PathBuf,
    path:      PathBuf,
    source:    String,
    output:    String,
    asset:     NamedNode,
    dark:      Option<dark::DarkRendition>,
}
impl PlantUmlFile {
    /// Resolve one explicitly configured local source. No generated SVG must
    /// exist.
    pub async fn configured(
        project: &str,
        processor: &NamedNode,
        source: &str,
        root: &Path,
        view: &RevisionView,
    ) -> Result<Self> {
        let root = async_fs_io::canonicalize(root).await?;
        let content = match view
            .optional(&NamedNode::new(project)?, "contentSource")
            .await?
        {
            Some(Term::Literal(value)) => {
                async_fs_io::canonicalize(root.join(value.value())).await?
            },
            None => root.clone(),
            _ => anyhow::bail!("contentSource must be a path literal"),
        };
        ensure!(
            content.starts_with(&root),
            "contentSource escapes project root"
        );
        let output = output_path(
            &root,
            &content,
            &view.text(processor, "destination").await?,
        )?;
        let path = Path::new(source);
        ensure!(
            path.components().all(|p| matches!(p, Component::Normal(_))) &&
                path.extension().is_some_and(|ext| ext == "puml"),
            "PlantUML source must be a project-relative .puml file"
        );
        let path = async_fs_io::canonicalize(root.join(path)).await?;
        ensure!(
            path.starts_with(&root),
            "PlantUML source escapes project root"
        );
        let dark = dark::DarkRendition::configured(
            project, processor, &root, &content, view,
        )
        .await?;
        Ok(Self {
            dark,
            project: project.into(),
            processor: processor.as_str().into(),
            root,
            path,
            source: source.into(),
            asset: identity("local-image-asset", &[project, &output]),
            output,
        })
    }
}
#[async_trait]
impl Collector for PlantUmlFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.source,
            describes: Described::File(self.path.clone().into()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut digest = Sha256::new();
        let light = source::expand(&self.root, &self.path, None).await?;
        rendition::Rendition {
            project: &self.project,
            source:  &self.source,
            variant: None,
            route:   &self.output,
            asset:   &self.asset,
        }
        .write(&self.root, light, stream, &mut digest)
        .await?;
        if let Some(dark) = &self.dark {
            let expanded = source::expand(
                &self.root,
                &self.path,
                Some(&dark.substitution),
            )
            .await?;
            rendition::Rendition {
                project: &self.project,
                source:  &self.source,
                variant: Some("dark"),
                route:   &dark.output,
                asset:   &dark.asset,
            }
            .write(&self.root, expanded, stream, &mut digest)
            .await?;
        }
        Ok(format!(
            "plantuml-source-v2:{}",
            hex::encode(digest.finalize())
        ))
    }
}

#[cfg(test)]
mod dark_tests;
#[cfg(test)]
mod tests {
    use {
        super::*,
        grapharch_collectors_rdf::RdfFile,
        grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
    };
    #[tokio::test]
    async fn configured_sources_retain_original_includes_and_predeclare_absent_outputs()
    -> Result<()> {
        let root = tempfile::tempdir()?;
        async_fs_io::ensure_dir(root.path().join("docs/theme")).await?;
        let original =
            "@startuml\n!include theme/light.puml\nclass A\n@enduml\n";
        async_fs_io::write_bytes(
            root.path().join("docs/diagram.puml"),
            (original).as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            root.path().join("docs/theme/light.puml"),
            ("skinparam backgroundColor transparent\n").as_ref(),
        )
        .await?;
        let definitions = root.path().join("project.ttl");
        async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:uml:project> a ga:Project; ga:contentSource "docs"; ga:collector <urn:uml:collector> .
<urn:uml:collector> a ga:CollectorUse; ga:collectorType ga:PlantUmlFileCollector; ga:source "docs/diagram.puml"; ga:destination "docs/diagrams/out/diagram.svg" ."#).as_ref()).await?;
        let dataset = Dataset::memory()?;
        let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
        RdfFile::new(
            "urn:uml:project",
            "urn:uml:definitions",
            definitions,
        )?
        .collect(&writer)
        .await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for("urn:uml:project").await?,
        );
        let map = grapharch_collector_support::diagram_bindings::bindings(
            &view,
            "urn:uml:project",
            root.path(),
            &root.path().join("docs"),
        )
        .await?;
        assert_eq!(map.len(), 1);
        assert!(
            !async_fs_io::try_exists(
                root.path().join("docs/diagrams/out/diagram.svg")
            )
            .await?
        );
        let collector = PlantUmlFile::configured(
            "urn:uml:project",
            &NamedNode::new("urn:uml:collector")?,
            "docs/diagram.puml",
            root.path(),
            &view,
        )
        .await?;
        collector.collect(&writer).await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for("urn:uml:project").await?,
        );
        let diagram = identity("plantuml-source", &[
            "urn:uml:project",
            "docs/diagram.puml",
        ]);
        assert!(
            view.text(&diagram, "body")
                .await?
                .contains("skinparam backgroundColor transparent")
        );
        let source = identity("plantuml-input", &[
            "urn:uml:project",
            "docs/diagram.puml",
        ]);
        assert_eq!(view.text(&source, "body").await?, original);
        assert_eq!(
            view.node(&diagram, "asset").await?,
            map["diagrams/out/diagram.svg"]
        );
        drop(writer);
        worker.await??;
        Ok(())
    }
}
