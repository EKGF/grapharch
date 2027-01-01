//! The pages of the Quality chapter and its sidebar.
use {
    super::{kinds::Kind, overview::Overview},
    crate::{
        catalog::Catalog,
        chapter_issues::ChapterIssues,
        header::Header,
        report::Report,
        sidebar_tree::{self, SidebarLink},
    },
    anyhow::{Result, ensure},
    grapharch_core::{
        chapter::ChapterIri,
        dataset::{identity, reasoning::DataCheck},
        diagnostics::Diagnostic,
    },
    grapharch_render_engine::{
        markup::{html_escape as esc, structural_heading},
        model::Plan,
    },
    oxrdf::NamedNode,
    std::path::Path,
};

/// The overview page, without `.html`.
const OVERVIEW: &str = "quality-issues-overview";
/// The complete report, without `.html`.
const COMPLETE: &str = "quality-issues";

/// The Quality chapter of a website that documents a repository.
#[derive(Default)]
pub(crate) struct QualityChapter {
    /// Nothing for a website without the chapter.
    shown: Option<Shown>,
}

struct Shown {
    target: NamedNode,
    check:  Option<DataCheck>,
    // bounded: the publication's quality issue budget.
    kinds:  Vec<Kind>,
    issues: usize,
}

impl Shown {
    fn id(&self, slug: &str) -> NamedNode {
        identity("website-report", &[self.target.as_str(), slug])
    }
}

impl QualityChapter {
    /// The address of the overview page.
    pub(crate) fn route() -> String { format!("{OVERVIEW}.html") }

    /// The chapter with the `issues` that are known. Only a website that
    /// shows the data or the facts of a repository has it, and only when its
    /// data was checked or something was found.
    pub(crate) async fn read(
        plan: &Plan,
        catalog: &Catalog,
        repository: bool,
        issues: &[Diagnostic],
    ) -> Result<Self> {
        let chapters = &catalog.chapters;
        if !chapters.shows(&ChapterIri::quality()) ||
            !(repository || chapters.has_sidebar(&ChapterIri::data()))
        {
            return Ok(Self::default());
        }
        let check = DataCheck::read(&plan.dataset, &plan.project).await?;
        if check.is_none() && issues.is_empty() {
            return Ok(Self::default());
        }
        Ok(Self {
            shown: Some(Shown {
                target: plan.target.clone(),
                check,
                kinds: Kind::all(issues),
                issues: issues.len(),
            }),
        })
    }

    pub(crate) fn is_shown(&self) -> bool { self.shown.is_some() }

    /// Whether `page` is one of the chapter.
    pub(crate) fn contains(&self, page: &str) -> bool {
        self.shown.as_ref().is_some_and(|shown| {
            [OVERVIEW, COMPLETE]
                .into_iter()
                .chain(shown.kinds.iter().map(|kind| kind.slug.as_str()))
                .any(|slug| shown.id(slug).as_str() == page)
        })
    }

    /// The sidebar of `page`, if it is one of the chapter.
    pub(crate) fn sidebar(&self, page: &str, prefix: &str) -> Option<String> {
        let shown = self.shown.as_ref().filter(|_| self.contains(page))?;
        let link = |slug: &str, label: &str| {
            let id = shown.id(slug);
            SidebarLink {
                id: id.as_str(),
                route: &format!("{slug}.html"),
                label,
                current: (id.as_str() == page).into(),
                hint: None,
                note: None,
            }
            .leaf(prefix)
        };
        let mut items = link(OVERVIEW, "Overview");
        if shown.issues > 0 {
            items.push_str(&link(
                COMPLETE,
                &format!("All issues ({})", shown.issues),
            ));
        }
        for kind in &shown.kinds {
            items.push_str(&link(
                &kind.slug,
                &format!(
                    "{} ({})",
                    kind.definition.title,
                    kind.issues.len()
                ),
            ));
        }
        Some(format!(
            "<nav aria-label=\"Quality\">{}</nav>",
            sidebar_tree::list(&items)
        ))
    }

    /// Write the overview and the page of every kind. `self` has all issues,
    /// also those found while the pages were written, which the menu of an
    /// earlier page cannot have.
    pub(crate) async fn write(
        &self,
        plan: &Plan,
        stage: &Path,
        catalog: &Catalog,
        header: &Header,
        (chapters, issues): (&ChapterIssues, &[Diagnostic]),
        files: &mut Vec<String>,
    ) -> Result<()> {
        let Some(shown) = &self.shown else {
            return Ok(());
        };
        let overview = Overview {
            check: shown.check.as_ref(),
            issues,
            kinds: &shown.kinds,
            chapters,
        }
        .html();
        let mut pages = vec![(OVERVIEW, "Quality", overview.into_bytes())];
        for kind in &shown.kinds {
            let mut body = Self::introduction(kind).into_bytes();
            grapharch_render_engine::quality::html_of_kind(
                &mut body,
                &kind.issues,
                &plan.quality_evidence,
                &|issue| ChapterIssues::page_route(catalog, issue),
            )
            .await?;
            body.extend_from_slice(b"</section>");
            pages.push((&kind.slug, &kind.definition.title, body));
        }
        for (slug, title, body) in pages {
            let route = format!("{slug}.html");
            ensure!(
                !files.contains(&route),
                "another page has the address {route} of a quality page"
            );
            Report {
                slug,
                title,
                body: &body,
                navigation_owner: None,
                breadcrumb_root: None,
            }
            .write(plan, stage, catalog, header)
            .await?;
            files.push(route);
        }
        Ok(())
    }

    /// What the kind means, before its issues.
    fn introduction(kind: &Kind) -> String {
        let mut html = format!(
            "<section class=\"quality-issue-group\">{}",
            structural_heading(1, &kind.definition.title, "quality-kind")
        );
        if let Some(explanation) = &kind.definition.explanation {
            html.push_str(&format!("<p>{}</p>", esc(explanation)));
        }
        let code = esc(&kind.code);
        html.push_str("<p>Code: ");
        html.push_str(
            &if kind.code.contains(':') {
                format!(
                    "<a href=\"{}\"><code>{code}</code></a>",
                    esc(kind.iri.as_str())
                )
            } else {
                format!("<code>{code}</code>")
            },
        );
        html.push_str("</p>");
        html
    }
}
