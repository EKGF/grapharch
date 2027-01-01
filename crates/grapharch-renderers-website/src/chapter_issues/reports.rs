//! One quality-issues report per chapter with issues.
use {
    super::{
        super::{
            catalog::Catalog,
            chapters::Chapters,
            header::Header,
            quality_chapter::QualityChapter,
            report::Report,
        },
        attribution::{Attribution, page_of},
    },
    anyhow::Result,
    grapharch_core::{chapter::ChapterIri, diagnostics::Diagnostic},
    grapharch_render_engine::model::Plan,
    std::path::Path,
};

/// One chapter's issues and the route of its report.
struct ChapterReport {
    chapter: ChapterIri,
    label:   String,
    slug:    String,
    /// The identity of the report page.
    id:      oxrdf::NamedNode,
    // bounded: the publication's quality issue budget.
    issues:  Vec<Diagnostic>,
}

/// The issues of every chapter that has any, in tab order.
#[derive(Default)]
pub(crate) struct ChapterIssues {
    // bounded: one report per declared chapter.
    reports: Vec<ChapterReport>,
}

impl ChapterIssues {
    /// Attribute `issues` to the chapters of the website.
    pub(crate) fn attribute(
        plan: &Plan,
        catalog: &Catalog,
        repository: bool,
        issues: &[Diagnostic],
    ) -> Self {
        let chapters: &Chapters = &catalog.chapters;
        let attribution = Attribution { plan, catalog, chapters, repository };
        let mut reports: Vec<ChapterReport> = Vec::new();
        for issue in issues {
            let chapter = attribution.chapter(issue);
            match reports.iter_mut().find(|report| report.chapter == chapter) {
                Some(report) => report.issues.push(issue.clone()),
                None => {
                    reports.push(ChapterReport {
                        label: chapters.label(&chapter).to_owned(),
                        slug: String::new(),
                        id: plan.target.clone(),
                        issues: vec![issue.clone()],
                        chapter,
                    })
                },
            }
        }
        reports.sort_by_key(|report| chapters.position(&report.chapter));
        let mut taken: Vec<String> = Vec::new(); // bounded: one per report.
        for report in &mut reports {
            let name = grapharch_core::page::slug(&report.label);
            let name = name.trim_matches('-');
            // The Quality chapter has pages with these names.
            let chapter = if name == "overview" || name.starts_with("of-") {
                "chapter-"
            } else {
                ""
            };
            let base = format!("quality-issues-{chapter}{name}");
            let mut slug = base.clone();
            let mut number = 1;
            while taken.contains(&slug) {
                number += 1;
                slug = format!("{base}-{number}");
            }
            taken.push(slug.clone());
            report.id = Self::id(plan, &slug);
            report.slug = slug;
        }
        Self { reports }
    }

    fn report(&self, chapter: &ChapterIri) -> Option<&ChapterReport> {
        self.reports
            .iter()
            .find(|report| &report.chapter == chapter)
    }

    /// The identity of a chapter report page.
    fn id(plan: &Plan, slug: &str) -> oxrdf::NamedNode {
        grapharch_core::dataset::identity("website-report", &[
            plan.target.as_str(),
            slug,
        ])
    }

    /// The chapter whose report `page` is.
    pub(crate) fn report_chapter(&self, page: &str) -> Option<&ChapterIri> {
        self.reports
            .iter()
            .find(|report| report.id.as_str() == page)
            .map(|report| &report.chapter)
    }

    /// The label, report name and number of issues of each chapter with any.
    pub(crate) fn counts(&self) -> impl Iterator<Item = (&str, &str, usize)> {
        self.reports.iter().map(|report| {
            (
                report.label.as_str(),
                report.slug.as_str(),
                report.issues.len(),
            )
        })
    }

    /// The address, from a page at the root, of the page that `issue` is
    /// about.
    pub(crate) fn page_route(
        catalog: &Catalog,
        issue: &Diagnostic,
    ) -> Option<String> {
        let page = catalog.pages.get(page_of(catalog, issue)?.as_str())?;
        Some(format!("./{}", page.route))
    }

    /// The last sidebar item of `chapter`: a rule, then its report link
    /// with the issue count; nothing when the chapter has no issues.
    pub(crate) fn sidebar_item(
        &self,
        chapter: &ChapterIri,
        page: &str,
        prefix: &str,
    ) -> String {
        let Some(report) = self.report(chapter) else {
            return String::new();
        };
        let title = format!("Quality issues ({})", report.issues.len());
        let item = super::super::sidebar_tree::SidebarLink {
            id:      report.id.as_str(),
            route:   &format!("{}.html", report.slug),
            label:   &title,
            current: (report.id.as_str() == page).into(),
            hint:    None,
            note:    None,
        }
        .leaf(prefix);
        format!(
            "<nav class=\"chapter-quality\" aria-label=\"Quality \
             issues\"><hr>{}</nav>",
            super::super::sidebar_tree::list(&item)
        )
    }

    /// Write each chapter's report beside the site's pages.
    pub(crate) async fn write(
        &self,
        plan: &Plan,
        stage: &Path,
        catalog: &Catalog,
        header: &Header,
        files: &mut Vec<String>,
    ) -> Result<()> {
        for report in &self.reports {
            let route = format!("{}.html", report.slug);
            anyhow::ensure!(
                !files.contains(&route),
                "authored page conflicts with the quality report route {route}"
            );
            // bounded: the publication diagnostic budget.
            let mut body = Vec::new();
            let title = format!("{} quality issues", report.label);
            grapharch_render_engine::quality::html_heading(
                &mut body,
                &report.issues,
                &title,
                &plan.quality_evidence,
                1,
            )
            .await?;
            // The way into the Quality chapter of a website without tabs.
            if header.quality.is_shown() {
                body.extend_from_slice(
                    format!(
                        "<p><a href=\"./{}\">Quality of the whole \
                         website</a></p>",
                        QualityChapter::route()
                    )
                    .as_bytes(),
                );
            }
            Report {
                slug:             &report.slug,
                title:            &title,
                body:             &body,
                navigation_owner: None,
                breadcrumb_root:  None,
            }
            .write(plan, stage, catalog, header)
            .await?;
            files.push(route);
        }
        Ok(())
    }
}
