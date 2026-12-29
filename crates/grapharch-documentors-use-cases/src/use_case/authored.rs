//! Attach native topology to existing authored pages without reproducing prose.
use {
    super::{
        escape,
        link,
        model::{Tree, UC},
        q,
        svg,
    },
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        ImageAsset,
        dataset::{Dataset, Stage, identity},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        documentor::Documentor,
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::time::Instant,
};
/// Generate relationships only for explicitly collected source-owned use cases.
pub struct AuthoredUseCaseDocumentor<'a> {
    dataset: &'a Dataset,
    project: &'a str,
}

impl<'a> AuthoredUseCaseDocumentor<'a> {
    /// Document the authored use cases of `project`.
    pub fn new(dataset: &'a Dataset, project: &'a str) -> Self {
        Self { dataset, project }
    }

    /// Say that `subject`, described in the file `path`, is not shown.
    async fn report_missing(
        &self,
        writer: &GraphWriter,
        processor: &NamedNode,
        subject: &NamedNode,
        path: &str,
    ) -> Result<()> {
        let mut stream = writer
            .begin_stage(
                self.project,
                processor.as_str(),
                subject.as_str(),
                &format!("authored-use-case-without-page-v1:{path}"),
                Stage::Document,
            )
            .await?;
        Observer {
            project:   self.project,
            processor: processor.as_str(),
            source:    subject.as_str(),
        }
        .contribute(
            &mut stream,
            subject,
            Diagnostic::new(
                Severity::Error,
                "use-case-without-page",
                format!(
                    "The page {path} is not published, so the relationships \
                     of its use case are left out"
                ),
                path,
            )
            .at(SourceLocation::file(path))
            .suggest(
                "Correct what keeps the page from being published, or move it \
                 out of the source of the use cases",
            ),
        )
        .await?;
        stream.complete().await
    }
}

#[async_trait]
impl Documentor for AuthoredUseCaseDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, project } = *self;
        let started = Instant::now();
        let snapshot = dataset.snapshot_document_input_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let bound_pages = super::authored_pages::read(dataset, &view).await?;
        tracing::debug!(
            phase = "authored-use-case-page-bindings",
            elapsed_ms = started.elapsed().as_millis(),
            cases = bound_pages.published.len()
        );
        let links = bound_pages
            .published
            .iter()
            .map(|(id, page)| (id.clone(), format!("/{}", page.route)))
            .collect(); // bounded: at most 256 authored use-case page routes.
        let typed = view.pattern(
            &format!(
                "?subject a <{UC}UseCase> ; {} ?path",
                term("sourcePath")
            ),
            0,
        );
        let mut sources = dataset
            .select(format!(
                "SELECT DISTINCT ?subject ?path WHERE {{ {typed} }} ORDER BY \
                 ?subject LIMIT 257"
            ))
            .await?;
        let mut tree = None;
        let processor = identity("authored-use-case-documentor", &[project]);
        for (subject, path) in &bound_pages.missing {
            self.report_missing(writer, &processor, subject, path)
                .await?;
        }
        // A use case without a page is named without a link.
        let mention = |tree: &Tree, id: &NamedNode| {
            if bound_pages.missing.contains_key(id) {
                escape(&tree.nodes[id].label)
            } else {
                link(tree, id)
            }
        };
        let mut count = 0;
        while let Some(row) = sources.next().await? {
            count += 1;
            ensure!(
                count <= 256,
                "authored use-case documentation exceeds 256 pages"
            );
            let (Term::NamedNode(subject), Term::Literal(path)) =
                (&row["subject"], &row["path"])
            else {
                anyhow::bail!("invalid authored use-case source binding")
            };
            if tree.is_none() {
                tree = Some(Tree::read(dataset, &view).await.with_context(
                    || {
                        format!(
                            "authored use-case topology including {}",
                            path.value()
                        )
                    },
                )?);
            }
            let tree = tree.as_ref().unwrap();
            let Some(page) = bound_pages.published.get(subject) else {
                continue;
            };
            let page = &page.id;
            let node = &tree.nodes[subject];
            let fragment = identity("authored-use-case-topology", &[
                project,
                subject.as_str(),
            ]);
            let topic = identity("authored-use-case-topic", &[
                project,
                subject.as_str(),
            ]);
            let asset = identity("authored-use-case-diagram", &[
                project,
                subject.as_str(),
            ]);
            let summary = grapharch_documentor_support::description::read(
                &view, subject, "en",
            )
            .await?
            .ok_or_else(|| {
                anyhow::anyhow!("authored use-case summary missing: {subject}")
            })?;
            let mut body = format!(
                "\n\n## Use-case relationships\n\n![Use-case neighborhood for \
                 {}]({asset} \
                 \"grapharch:interactive-svg;page-lead\")\n\n{summary}{}",
                escape(&node.label),
                "\n\nSolid lines show ownership; dashed lines show reuse. The \
                 current use case is boxed.\n\n**Ownership parent:** "
            );
            if let Some(parent) = &node.parent {
                body.push_str(&mention(tree, parent));
            } else {
                body.push_str("Independent root");
            }
            body.push_str("\n\n**Used in:** ");
            if node.used_in.is_empty() {
                body.push_str("None asserted");
            } else {
                for (index, target) in node.used_in.iter().enumerate() {
                    if index > 0 {
                        body.push_str(", ");
                    }
                    body.push_str(&mention(tree, target));
                }
            }
            for (heading, reuse) in
                [("Ownership children", false), ("Reused components", true)]
            {
                let children = if reuse {
                    tree.sorted(
                        tree.nodes
                            .iter()
                            .filter(|(_, node)| node.used_in.contains(subject))
                            .map(|(id, _)| id.clone())
                            .collect(),
                    )
                } else {
                    tree.children(subject, false)
                };
                if !children.is_empty() {
                    body.push_str(&format!("\n\n**{heading}:**\n\n"));
                    for child in children {
                        body.push_str(&format!(
                            "- {}\n",
                            mention(tree, &child)
                        ));
                    }
                }
            }
            ensure!(
                body.len() <= 256 * 1024,
                "authored topology fragment exceeds 256 KiB"
            );
            let diagram = svg::diagram_with_links(tree, subject, &links)?;
            let revision = format!(
                "authored-topology-v1:{}",
                hex::encode(Sha256::digest(
                    format!("{body}{diagram}").as_bytes()
                ))
            );
            let mut stream = writer
                .begin_stage(
                    project,
                    processor.as_str(),
                    subject.as_str(),
                    &revision,
                    Stage::Document,
                )
                .await?;
            ImageAsset {
                project,
                processor: processor.as_str(),
                source: subject.as_str(),
                id: &asset,
            }
            .write(diagram.as_bytes(), "image/svg+xml", &mut stream)
            .await?;
            let reference = identity("authored-use-case-image-reference", &[
                fragment.as_str(),
            ]);
            let contribution = identity("contribution", &[
                project,
                processor.as_str(),
                subject.as_str(),
            ]);
            for quad in [
                q(&processor, "type", term("DocumentorUse")),
                q(&contribution, "type", term("Contribution")),
                q(&contribution, "project", NamedNode::new(project)?),
                q(&contribution, "processor", processor.clone()),
                q(
                    &contribution,
                    "source",
                    Literal::new_simple_literal(subject.as_str()),
                ),
                q(
                    &contribution,
                    "revision",
                    Literal::new_simple_literal(&revision),
                ),
                q(&fragment, "contribution", contribution),
                q(page, "topic", topic.clone()),
                q(&topic, "type", term("Topic")),
                q(&topic, "type", term("Component")),
                q(&topic, "partOf", page.clone()),
                q(&topic, "fragment", fragment.clone()),
                q(
                    &topic,
                    "headingAnchor",
                    Literal::new_simple_literal("use-case-relationships"),
                ),
                q(&fragment, "type", term("Fragment")),
                q(&fragment, "subject", subject.clone()),
                q(&fragment, "partOf", page.clone()),
                q(
                    &fragment,
                    "body",
                    Literal::new_simple_literal(body),
                ),
                q(
                    &fragment,
                    "format",
                    Literal::new_simple_literal("text/markdown"),
                ),
                q(&fragment, "order", Literal::from(10000_u32)),
                q(&fragment, "inputRevision", snapshot.clone()),
                q(&fragment, "asset", asset.clone()),
                q(&fragment, "reference", reference.clone()),
                q(&reference, "type", term("ExternalReference")),
                q(
                    &reference,
                    "imagePresentation",
                    Literal::new_simple_literal("interactive-svg"),
                ),
                q(&reference, "asset", asset.clone()),
                q(
                    &reference,
                    "url",
                    Literal::new_simple_literal(asset.as_str()),
                ),
                Quad::new(
                    reference,
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/identifier",
                    ),
                    Literal::new_simple_literal(asset.as_str()),
                    GraphName::DefaultGraph,
                ),
            ] {
                stream.write(quad).await?;
            }
            stream.complete().await?;
        }
        tracing::debug!(
            phase = "authored-use-case-documentation",
            elapsed_ms = started.elapsed().as_millis(),
            cases = count
        );
        Ok(())
    }
}
