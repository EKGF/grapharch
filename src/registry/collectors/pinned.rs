//! Configured collector uses over one pinned Git content tree. Uses are read
//! from a definitions-only view, so collected content cannot register further
//! collectors or change their settings.
use {
    anyhow::{Context, Result, bail, ensure},
    grapharch_collectors_git::{
        HtmlPreambleFile,
        git::{GitCodeFile, GitMarkdownFile, RepositoryScan},
    },
    grapharch_core::{
        Collector,
        CollectorUse,
        collect_all,
        collector_kind::CollectorKind,
        family_limits::AUTHORED_ASSETS,
        scope_inclusion,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
    std::{collections::HashSet, path::Path, sync::Arc},
};

/// Build the configured existing collectors over `tree` and run them with
/// bounded concurrency. `definitions` must be a definitions-only view.
pub async fn collect(
    tree: &RepositoryScan,
    definitions: &RevisionView,
    project: &NamedNode,
    writer: &GraphWriter,
    concurrency: usize,
) -> Result<()> {
    let uses = CollectorUse::configured(definitions, project).await?;
    let mut work = Vec::<Arc<dyn Collector>>::new(); // bounded: COLLECTOR_USES and AUTHORED_ASSETS.
    let mut fragments = HashSet::new(); // bounded: one fragment per use.
    let mut images = HashSet::new(); // bounded: AUTHORED_ASSETS sources.
    for CollectorUse { processor, kind } in &uses {
        let configured = Use { view: definitions, processor, kind: *kind };
        work.extend(
            configured
                .collectors(tree, project, &mut fragments, &mut images)
                .await
                .with_context(|| {
                    format!("configured collector use {processor}")
                })?,
        );
    }
    collect_all(work, writer, concurrency).await
}

struct Use<'a> {
    view:      &'a RevisionView,
    processor: &'a NamedNode,
    kind:      CollectorKind,
}

impl Use<'_> {
    async fn collectors(
        &self,
        tree: &RepositoryScan,
        project: &NamedNode,
        fragments: &mut HashSet<NamedNode>,
        images: &mut HashSet<String>,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        ensure!(
            matches!(
                self.kind,
                CollectorKind::Image |
                    CollectorKind::RdfFile |
                    CollectorKind::CodeFile |
                    CollectorKind::HtmlPreamble |
                    CollectorKind::MarkdownFile |
                    CollectorKind::MarkdownPage
            ),
            "collectorType {:?} is not supported over a pinned Git tree",
            self.kind
        );
        let blob = tree
            .blob(Path::new(
                &self.view.text(self.processor, "sourcePath").await?,
            ))
            .await?;
        let processor = self.processor.as_str();
        Ok(match self.kind {
            CollectorKind::Image => {
                vec![blob.image_collector(
                    processor,
                    self.view.node(self.processor, "asset").await?,
                )?]
            },
            CollectorKind::RdfFile => {
                // An RDF renderer target publishes the source's exact text.
                let retain =
                    self.view.is_object_of("rdfSource", self.processor).await?;
                vec![blob.rdf_collector(processor, retain)?]
            },
            CollectorKind::CodeFile => {
                vec![Arc::new(GitCodeFile::new(
                    project.as_str(),
                    processor,
                    blob,
                    self.fragment(fragments).await?,
                    self.view.node(self.processor, "subject").await?,
                    &self.view.text(self.processor, "format").await?,
                )?)]
            },
            CollectorKind::HtmlPreamble => {
                vec![Arc::new(HtmlPreambleFile::from_git(
                    project.as_str(),
                    processor,
                    &blob,
                    self.fragment(fragments).await?,
                )?)]
            },
            CollectorKind::MarkdownFile | CollectorKind::MarkdownPage => {
                let page = self.kind == CollectorKind::MarkdownPage;
                let mut markdown = GitMarkdownFile::new(
                    blob,
                    processor,
                    self.fragment(fragments).await?,
                    page,
                )?;
                if page {
                    markdown = markdown.with_page_hints(
                        self.page_title().await?,
                        self.view.text(self.processor, "route").await?,
                    )?;
                }
                let mut work = Vec::new(); // bounded: 64 images per document.
                for image in markdown.image_collectors().await? {
                    if images.insert(image.identity()?.source.to_owned()) {
                        ensure!(
                            images.len() <= AUTHORED_ASSETS,
                            "Git content exceeds the {AUTHORED_ASSETS}-image \
                             budget"
                        );
                        work.push(image);
                    }
                }
                work.push(Arc::new(markdown));
                work
            },
            _ => unreachable!("kinds over a pinned tree are checked above"),
        })
    }

    async fn fragment(
        &self,
        fragments: &mut HashSet<NamedNode>,
    ) -> Result<NamedNode> {
        let fragment = self.view.node(self.processor, "fragment").await?;
        scope_inclusion::fragment_scopes(self.view, self.processor, &fragment)
            .await?;
        ensure!(
            fragments.insert(fragment.clone()),
            "duplicate authored fragment {fragment}"
        );
        Ok(fragment)
    }

    async fn page_title(&self) -> Result<String> {
        match self
            .view
            .optional_by(
                self.processor,
                &NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
            )
            .await?
        {
            Some(Term::Literal(title)) => Ok(title.value().to_owned()),
            Some(_) => bail!("page dct:title must be a literal"),
            None => bail!("page collector requires dct:title"),
        }
    }
}

#[cfg(test)]
mod tests;
