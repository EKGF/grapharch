//! The home page of a website whose files have none.
use {
    super::{left_out_pages::LeftOutPages, page_addresses::PageAddresses},
    anyhow::Result,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
};

/// A home page that lists the pages of a website.
pub(crate) struct ComposedHome<'a> {
    /// The title of the website.
    pub(crate) title: &'a str,
    /// The path at which others refer to the home page.
    pub(crate) path:  &'a str,
}

impl ComposedHome<'_> {
    /// The path of a home page that no file has.
    pub(crate) const PATH: &'static str = "index.md";

    /// Whether the website has a home page.
    pub(crate) async fn exists(view: &RevisionView) -> Result<bool> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?page WHERE {{ {} }} LIMIT 1",
                view.pattern(
                    &format!(
                        "?page a {} ; {} \"\"",
                        term("Page"),
                        term("route")
                    ),
                    0
                )
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }

    /// Write a home page for `project` when it has none because a page of its
    /// own could not be read.
    pub(super) async fn stand_in(
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &str,
        left_out: &LeftOutPages,
    ) -> Result<()> {
        if left_out.is_empty() {
            return Ok(());
        }
        let project = NamedNode::new(project)?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        let title = grapharch_render_engine::title(&view, &project).await?;
        ComposedHome {
            title: &title,
            path:  left_out.home().unwrap_or(Self::PATH),
        }
        .write(dataset, writer, &project)
        .await
    }

    /// Write the home page of `project`, unless it has one.
    pub(crate) async fn write(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
    ) -> Result<()> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        if Self::exists(&view).await? {
            return Ok(());
        }
        let title = self.title;
        let mut rows = dataset
            .select(format!(
                "SELECT ?path ?title WHERE {{ {} }} ORDER BY ?path",
                view.pattern(
                    &format!(
                        "?page a {} ; {} ?path ; \
                         <http://purl.org/dc/terms/title> ?title",
                        term("Page"),
                        term("sourcePath")
                    ),
                    0
                )
            ))
            .await?;
        let left_out = PageAddresses::left_out(&view).await?;
        let mut body = format!("# {title}\n\n"); // bounded: AUTHORED_MAX_PAGES pages.
        while let Some(row) = rows.next().await? {
            if let (Term::Literal(path), Term::Literal(title)) =
                (&row["path"], &row["title"]) &&
                !left_out.contains(path.value())
            {
                body.push_str(&format!(
                    "- [{}]({})\n",
                    title.value().replace(['[', ']'], ""),
                    path.value()
                ));
            }
        }
        let id = identity("quick-home", &[project.as_str()]);
        grapharch_collectors_markdown::MarkdownFile::generated(
            project.as_str(),
            "urn:grapharch:quick-home",
            grapharch_core::GeneratedPage {
                source: project.as_str(),
                id: &id,
                path: self.path,
                title,
                route: "",
                body,
                revision: "quick-home-v1".into(),
            },
        )?
        .collect(writer)
        .await
    }
}
