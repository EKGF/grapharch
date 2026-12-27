//! One generated publication artifact, retained in bounded binary KG chunks.
use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    base64::{Engine, engine::general_purpose::STANDARD},
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::PathBuf,
    tokio::io::AsyncReadExt,
};

pub const MAX_ARTIFACT_BYTES: u64 =
    grapharch_core::family_limits::ARTIFACT_BYTES;
pub struct PublishedArtifactFile {
    project:   String,
    processor: String,
    path:      PathBuf,
    route:     String,
    id:        NamedNode,
    pdf:       bool,
    /// What an exported graph holds, apart from the record of the run that
    /// exported it.
    snapshot:  Option<NamedNode>,
}
impl PublishedArtifactFile {
    pub fn new(project: &str, path: PathBuf, route: String) -> Result<Self> {
        ensure!(
            !route.is_empty() &&
                route.split('/').all(|part| {
                    !part.is_empty() &&
                        part != "." &&
                        part != ".." &&
                        part.chars().all(|c| {
                            c.is_ascii_alphanumeric() ||
                                matches!(c, '.' | '-' | '_' | '~')
                        })
                }),
            "invalid showcase artifact route"
        );
        Ok(Self {
            project: project.into(),
            processor: identity("published-artifact-collector", &[
                project, &route,
            ])
            .into_string(),
            id: identity("published-artifact", &[project, &route]),
            path,
            route,
            pdf: false,
            snapshot: None,
        })
    }

    pub fn is_pdf(path: &std::path::Path) -> bool {
        grapharch_core::source_format::is_pdf(path)
    }

    pub fn pdf(project: &str, path: PathBuf, route: String) -> Result<Self> {
        let mut asset = Self::new(project, path, format!("downloads/{route}"))?;
        asset.pdf = true;
        Ok(asset)
    }

    /// The graph exported to `path`, which holds `snapshot`. The file also has
    /// the random names of the run, so the snapshot identifies it: the
    /// pages that link to it are then the same in every build of the same
    /// sources.
    pub fn graph(
        project: &str,
        path: PathBuf,
        route: String,
        snapshot: NamedNode,
    ) -> Result<Self> {
        let mut asset = Self::new(project, path, route)?;
        asset.snapshot = Some(snapshot);
        Ok(asset)
    }

    pub fn id(&self) -> NamedNode { self.id.clone() }

    /// A document of the project is a file. A graph and the output of a
    /// showcase are what GraphArch itself made.
    fn describes(&self) -> Described {
        if self.pdf {
            Described::File(self.path.clone().into())
        } else {
            Described::Project
        }
    }

    fn quad(
        &self,
        subject: &NamedNode,
        field: &str,
        object: impl Into<Term>,
    ) -> Quad {
        Quad::new(
            subject.clone(),
            if field == "type" {
                NamedNode::new_unchecked(RDF_TYPE)
            } else {
                term(field)
            },
            object,
            GraphName::DefaultGraph,
        )
    }
}
#[async_trait]
impl Collector for PublishedArtifactFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.route,
            describes: self.describes(),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        if self.snapshot.is_some() {
            stream.records_run();
        }
        let mut file = async_fs_io::AsyncFile::open(&self.path).await?;
        if self.pdf {
            let mut magic = [0; 5];
            file.read_exact(&mut magic).await?;
            ensure!(
                &magic == b"%PDF-",
                "invalid PDF download {}",
                self.route
            );
            tokio::io::AsyncSeekExt::rewind(&mut file).await?;
        }
        let mut buffer = vec![0u8; 48 * 1024]; // bounded: one base64 content chunk.
        let mut total = 0u64;
        let mut index = 0u32;
        let mut hash = Sha256::new();
        loop {
            let length = file.read(&mut buffer).await?;
            if length == 0 {
                break;
            }
            total += length as u64;
            ensure!(
                total <= MAX_ARTIFACT_BYTES,
                "showcase artifact exceeds {}-byte budget",
                MAX_ARTIFACT_BYTES
            );
            hash.update(&buffer[..length]);
            let chunk = identity("published-artifact-chunk", &[
                self.id.as_str(),
                &index.to_string(),
            ]);
            for quad in [
                self.quad(&self.id, "chunk", chunk.clone()),
                self.quad(&chunk, "order", Literal::from(index)),
                self.quad(
                    &chunk,
                    "base64",
                    Literal::new_simple_literal(
                        STANDARD.encode(&buffer[..length]),
                    ),
                ),
            ] {
                stream.write(quad).await?;
            }
            index += 1;
        }
        let digest = hex::encode(hash.finalize());
        let content = self
            .snapshot
            .as_ref()
            .map_or(digest.as_str(), NamedNode::as_str);
        let revision =
            format!("published-artifact-v2:{}:{content}", self.route);
        let contribution = identity("contribution", &[
            &self.project,
            &self.processor,
            &self.route,
        ]);
        for quad in [
            self.quad(
                &NamedNode::new(&self.processor)?,
                "type",
                term("Processor"),
            ),
            self.quad(&self.id, "type", term("BinaryAsset")),
            self.quad(
                &self.id,
                "route",
                Literal::new_simple_literal(&self.route),
            ),
            self.quad(
                &self.id,
                "sourcePath",
                Literal::new_simple_literal(
                    if self.pdf {
                        self.route
                            .strip_prefix("downloads/")
                            .expect("PDF download namespace")
                    } else {
                        &self.route
                    },
                ),
            ),
            self.quad(
                &self.id,
                "contentDigest",
                Literal::new_simple_literal(digest),
            ),
            self.quad(
                &self.id,
                "contentSize",
                Literal::from(total as i64),
            ),
            self.quad(&self.id, "contribution", contribution.clone()),
            self.quad(&contribution, "type", term("Contribution")),
            self.quad(
                &contribution,
                "project",
                NamedNode::new(&self.project)?,
            ),
            self.quad(
                &contribution,
                "processor",
                NamedNode::new(&self.processor)?,
            ),
            self.quad(
                &contribution,
                "source",
                Literal::new_simple_literal(&self.route),
            ),
            self.quad(
                &contribution,
                "revision",
                Literal::new_simple_literal(&revision),
            ),
        ] {
            stream.write(quad).await?;
        }
        if self.pdf {
            stream
                .write(self.quad(
                    &self.id,
                    "format",
                    Literal::new_simple_literal("application/pdf"),
                ))
                .await?;
        }
        Ok(revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn retained_publications_can_exceed_thirty_two_mib() -> Result<()> {
        use grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        };
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("large.html");
        std::fs::File::create(&path)?.set_len(33 * 1024 * 1024)?;
        let dataset = Dataset::memory()?;
        let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
        let artifact = PublishedArtifactFile::new(
            "urn:large:project",
            path,
            "large.html".into(),
        )?;
        artifact.collect(&writer).await?;
        let snapshot = dataset.snapshot().await?;
        let view = grapharch_core::view::RevisionView::new(dataset, snapshot);
        assert_eq!(
            view.text(&artifact.id(), "contentSize").await?,
            (33 * 1024 * 1024u64).to_string()
        );
        drop(writer);
        worker.await??;
        Ok(())
    }

    /// The snapshot of a website that publishes the export of a dataset
    /// built for this call.
    async fn website_with_an_exported_graph() -> Result<NamedNode> {
        use grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        };
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("documentation.nq");
        let inner = Dataset::memory()?;
        let attempt = inner
            .begin("urn:inner", "urn:processor", "source", "r1")
            .await?;
        attempt
            .push(vec![Quad::new(
                NamedNode::new("urn:subject")?,
                term("source"),
                Literal::new_simple_literal("value"),
                GraphName::DefaultGraph,
            )])
            .await?;
        attempt.complete().await?;
        let snapshot = inner.snapshot().await?;
        inner.export(path.clone()).await?;
        let outer = Dataset::memory()?;
        let (writer, worker) = graph_writer(outer.clone(), 2, 1024 * 1024)?;
        PublishedArtifactFile::graph(
            "urn:outer",
            path,
            "documentation.nq".into(),
            snapshot,
        )?
        .collect(&writer)
        .await?;
        drop(writer);
        worker.await??;
        outer.snapshot().await
    }

    #[tokio::test]
    async fn an_exported_graph_does_not_tell_its_run_to_the_website()
    -> Result<()> {
        assert_eq!(
            website_with_an_exported_graph().await?,
            website_with_an_exported_graph().await?
        );
        Ok(())
    }

    #[test]
    fn code_reference_escapes_are_valid_artifact_routes() -> Result<()> {
        // Code URLs escape other bytes as `~hh`, such as an npm scope.
        PublishedArtifactFile::new(
            "urn:p",
            "index.html".into(),
            "code/deliverables/npm/~40dataroadinc~2fversioning/index.html"
                .into(),
        )?;
        for invalid in ["a/../b", "a//b", "a/b c"] {
            assert!(
                PublishedArtifactFile::new("urn:p", "x".into(), invalid.into())
                    .is_err(),
                "{invalid}"
            );
        }
        Ok(())
    }
}
