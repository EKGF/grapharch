//! The distribution record every claimed file has.
use {
    crate::vocabulary::{dcat, dct, xsd},
    anyhow::{Context, Result},
    grapharch_core::{
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::path::{Path, PathBuf},
};

pub(crate) const PROCESSOR: &str = "urn:grapharch:use-case-files";

/// One claimed file of the use case dataset.
pub(crate) struct ClaimedFile {
    pub(crate) project:  NamedNode,
    pub(crate) path:     PathBuf,
    pub(crate) relative: String,
}

/// How a distribution's bytes are described.
pub(crate) struct Format {
    pub(crate) media_type: String,
    pub(crate) label:      String,
    pub(crate) bytes:      u64,
}

impl ClaimedFile {
    pub(crate) fn new(
        project: &NamedNode,
        root: &Path,
        path: &Path,
    ) -> Result<Self> {
        Ok(Self {
            project:  project.clone(),
            path:     path.to_owned(),
            relative: grapharch_core::page::source_path(root, path)?,
        })
    }

    pub(crate) fn source(&self) -> Result<&str> {
        self.path.to_str().with_context(|| {
            format!(
                "use case file path is not UTF-8: {}",
                self.path.display()
            )
        })
    }

    pub(crate) fn distribution(&self) -> NamedNode {
        identity("use-case-distribution", &[
            self.project.as_str(),
            &self.relative,
        ])
    }

    /// Record the file as a distribution of the one use case dataset.
    pub(crate) async fn describe(
        &self,
        stream: &mut ContributionStream,
        format: Format,
    ) -> Result<()> {
        let dataset =
            grapharch_core::use_cases::dataset_iri(self.project.as_str());
        let catalog = identity("data-catalog", &[self.project.as_str()]);
        let distribution = self.distribution();
        let contribution = identity("contribution", &[
            self.project.as_str(),
            PROCESSOR,
            self.source()?,
        ]);
        let name = self.relative.rsplit('/').next().unwrap_or(&self.relative);
        let rdf_type = NamedNode::new_unchecked(RDF_TYPE);
        let text = |value: &str| Term::from(Literal::new_simple_literal(value));
        let facts: [(&NamedNode, NamedNode, Term); 14] = [
            (&catalog, rdf_type.clone(), dcat("Catalog").into()),
            (&catalog, dcat("dataset"), dataset.clone().into()),
            (&dataset, rdf_type.clone(), dcat("Dataset").into()),
            (
                &dataset,
                rdf_type.clone(),
                term("UseCaseDataset").into(),
            ),
            (&dataset, dct("title"), text("Use cases")),
            (
                &dataset,
                dcat("distribution"),
                distribution.clone().into(),
            ),
            (
                &distribution,
                rdf_type,
                dcat("Distribution").into(),
            ),
            (&distribution, dct("title"), text(name)),
            (
                &distribution,
                term("distributionPath"),
                text(&self.relative),
            ),
            (
                &distribution,
                dcat("mediaType"),
                NamedNode::new(format!(
                    "https://www.iana.org/assignments/media-types/{}",
                    format.media_type
                ))?
                .into(),
            ),
            (&distribution, dct("format"), text(&format.label)),
            (
                &distribution,
                dcat("byteSize"),
                count(format.bytes),
            ),
            (
                &distribution,
                term("contribution"),
                contribution.clone().into(),
            ),
            (
                &contribution,
                term("source"),
                text(self.source()?),
            ),
        ];
        for (subject, predicate, object) in facts {
            fact(stream, subject, predicate, object).await?;
        }
        Ok(())
    }

    /// Report a quality issue of this file without failing the build.
    pub(crate) async fn issue(
        &self,
        stream: &mut ContributionStream,
        code: &str,
        message: String,
        suggestion: &str,
    ) -> Result<()> {
        let source = self.source()?;
        Observer {
            project: self.project.as_str(),
            processor: PROCESSOR,
            source,
        }
        .contribute(
            stream,
            &self.distribution(),
            Diagnostic::new(
                Severity::Warning,
                code,
                message,
                self.relative.as_str(),
            )
            .at(SourceLocation::file(source))
            .suggest(suggestion),
        )
        .await
    }
}

pub(crate) fn count(value: u64) -> Term {
    Literal::new_typed_literal(value.to_string(), xsd("nonNegativeInteger"))
        .into()
}

pub(crate) async fn fact(
    stream: &mut ContributionStream,
    subject: &NamedNode,
    predicate: NamedNode,
    object: Term,
) -> Result<()> {
    stream
        .write(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ))
        .await
}
