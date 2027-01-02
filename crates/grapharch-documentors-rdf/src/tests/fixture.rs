//! RDF files of a project, collected as a build does.
use {
    crate::{CollectedFile, RdfSource, RdfSources, SubjectBound},
    anyhow::Result,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        file_identity::testing::graph_writer,
        source_file::SourceRoot,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
};

const PREFIXES: &str = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
    @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
    @prefix : <https://example.org/harbour#> .\n";

pub(super) fn harbour(name: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("https://example.org/harbour#{name}"))
}

pub(super) struct Fixture {
    pub(super) dataset: Dataset,
    pub(super) writer:  GraphWriter,
    pub(super) project: NamedNode,
    directory:          tempfile::TempDir,
    files:              Vec<String>,
}

impl Fixture {
    /// Collect `files`, each a path and Turtle without its prefixes.
    pub(super) async fn of(files: &[(&str, &str)]) -> Result<Self> {
        let dataset = Dataset::memory()?;
        let (writer, _) = graph_writer(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let directory = tempfile::tempdir()?;
        let project = NamedNode::new("urn:test:project")?;
        for (name, turtle) in files {
            let path = directory.path().join(name);
            std::fs::write(&path, format!("{PREFIXES}{turtle}"))?;
            let collector = identity("quick-source", &[project.as_str(), name]);
            RdfFile::new(project.as_str(), collector.as_str(), path)?
                .collect(&writer)
                .await?;
        }
        Ok(Self {
            dataset,
            writer,
            project,
            directory,
            files: files.iter().map(|(name, _)| (*name).to_owned()).collect(),
        })
    }

    pub(super) async fn sources(
        &self,
        has_home: bool,
        bound: SubjectBound,
    ) -> Result<RdfSources> {
        let root = SourceRoot::at(self.directory.path());
        RdfSource::read_all(
            &self.dataset,
            &self.project,
            self.files
                .iter()
                .map(|name| {
                    CollectedFile {
                        file:     root.file(self.directory.path().join(name)),
                        relative: name.clone(),
                    }
                })
                .collect(),
            has_home,
            bound,
        )
        .await
    }

    pub(super) async fn view(&self) -> Result<RevisionView> {
        Ok(RevisionView::new(
            self.dataset.clone(),
            self.dataset.snapshot_for(self.project.as_str()).await?,
        ))
    }

    /// The values of `?value` where `pattern` holds, in order.
    pub(super) async fn values(&self, pattern: &str) -> Result<Vec<String>> {
        let view = self.view().await?;
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT ?value WHERE {{ {} }} ORDER BY ?order ?value",
                view.pattern(pattern, 0)
            ))
            .await?;
        let mut values = Vec::new();
        while let Some(row) = rows.next().await? {
            values.push(match &row["value"] {
                Term::NamedNode(node) => node.as_str().to_owned(),
                Term::Literal(literal) => literal.value().to_owned(),
                other => other.to_string(),
            });
        }
        Ok(values)
    }
}
