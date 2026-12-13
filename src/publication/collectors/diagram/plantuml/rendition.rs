//! One rendered SVG of a PlantUML source: its expanded diagram, the include
//! closure it was expanded from, and the generated asset it fills.
use {
    super::source::Expanded,
    crate::publication::core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    anyhow::{Result, ensure},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::Path,
};

pub(super) struct Rendition<'a> {
    pub project: &'a str,
    pub source:  &'a str,
    /// `None` for the authored diagram, `Some("dark")` for a theme variant.
    pub variant: Option<&'a str>,
    pub route:   &'a str,
    pub asset:   &'a NamedNode,
}

impl Rendition<'_> {
    fn diagram(&self) -> NamedNode {
        match self.variant {
            None => identity("plantuml-source", &[self.project, self.source]),
            Some(variant) => {
                identity("plantuml-source", &[
                    self.project,
                    self.source,
                    variant,
                ])
            },
        }
    }

    fn quad(id: &NamedNode, predicate: &str, value: impl Into<Term>) -> Quad {
        Quad::new(
            id.clone(),
            if predicate == "type" {
                NamedNode::new_unchecked(RDF_TYPE)
            } else {
                term(predicate)
            },
            value,
            GraphName::DefaultGraph,
        )
    }

    pub(super) async fn write(
        &self,
        root: &Path,
        expanded: Expanded,
        stream: &mut ContributionStream,
        digest: &mut Sha256,
    ) -> Result<()> {
        let code = &expanded.code;
        ensure!(
            code.lines()
                .filter(|s| s.trim_start().starts_with("@startuml"))
                .count() ==
                1 &&
                code.lines().filter(|s| s.trim() == "@enduml").count() == 1,
            "PlantUML file must contain exactly one @startuml/@enduml diagram"
        );
        let diagram = self.diagram();
        for value in [
            Self::quad(&diagram, "type", term("Example")),
            Self::quad(
                &diagram,
                "language",
                Literal::new_simple_literal("plantuml"),
            ),
            Self::quad(
                &diagram,
                "body",
                Literal::new_simple_literal(code),
            ),
            Self::quad(
                &diagram,
                "sourcePath",
                Literal::new_simple_literal(self.source),
            ),
            Self::quad(
                &diagram,
                "route",
                Literal::new_simple_literal(self.route),
            ),
            Self::quad(&diagram, "asset", self.asset.clone()),
        ] {
            stream.write(value).await?;
        }
        digest.update(self.variant.unwrap_or_default().as_bytes());
        digest.update([0]);
        for (path, body) in expanded.sources {
            let path =
                crate::publication::core::page::source_path(root, &path)?;
            let source = identity("plantuml-input", &[self.project, &path]);
            digest.update(path.as_bytes());
            digest.update([0]);
            digest.update(body.as_bytes());
            for value in [
                Self::quad(&source, "type", term("Example")),
                Self::quad(
                    &source,
                    "language",
                    Literal::new_simple_literal("plantuml-source"),
                ),
                Self::quad(
                    &source,
                    "sourcePath",
                    Literal::new_simple_literal(path),
                ),
                Self::quad(&source, "body", Literal::new_simple_literal(body)),
            ] {
                stream.write(value).await?;
            }
            stream
                .write(Quad::new(
                    diagram.clone(),
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/hasPart",
                    ),
                    source,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(())
    }
}
