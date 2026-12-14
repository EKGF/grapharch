//! Which chapter a quality issue belongs to.
use {
    super::super::{catalog::Catalog, chapters::Chapters},
    crate::publication::{
        core::{
            chapter::ChapterIri,
            diagnostics::Diagnostic,
            repository::software_project::SoftwareProject,
        },
        renderers::engine::model::Plan,
    },
    oxrdf::NamedNode,
};

/// Decides the chapter of each issue from the page it concerns.
pub(super) struct Attribution<'a> {
    pub(super) plan:       &'a Plan,
    pub(super) catalog:    &'a Catalog,
    pub(super) chapters:   &'a Chapters,
    /// Whether the website shows the Repository chapter.
    pub(super) repository: bool,
}

impl Attribution<'_> {
    /// The chapter whose report lists `issue`. An issue about a page
    /// belongs to that page's chapter; one about the repository facts, or
    /// about no page at all, belongs to Repository, the chapter of the
    /// project as a whole, or to Documentation on a site without one.
    pub(super) fn chapter(&self, issue: &Diagnostic) -> ChapterIri {
        let fallback = self.fallback();
        if self.repository && self.about_repository(issue) {
            return fallback;
        }
        if let Some(chapter) = self.declared(issue) {
            return chapter;
        }
        let Some(page) = self.page(issue) else {
            return fallback;
        };
        let chapter = if self.chapters.is_project(page.as_str()) {
            ChapterIri::documentation()
        } else {
            self.chapters
                .chapter(page.as_str())
                .cloned()
                .unwrap_or_else(ChapterIri::documentation)
        };
        if self.chapters.has_sidebar(&chapter) {
            chapter
        } else {
            fallback
        }
    }

    /// Repository when the website shows it, else Documentation.
    pub(super) fn fallback(&self) -> ChapterIri {
        if self.repository {
            ChapterIri::repository()
        } else {
            ChapterIri::documentation()
        }
    }

    fn about_repository(&self, issue: &Diagnostic) -> bool {
        issue.reference == SoftwareProject::iri(&self.plan.project).as_str()
    }

    /// The custom chapter whose own declaration the issue is about.
    fn declared(&self, issue: &Diagnostic) -> Option<ChapterIri> {
        self.chapters.declared(&issue.reference)
    }

    /// The selected page the issue is about: the page of its fragment,
    /// of its source file, or of the subject it names.
    fn page(&self, issue: &Diagnostic) -> Option<NamedNode> {
        let catalog = self.catalog;
        if let Some(fragment) = &issue.source_fragment &&
            let Ok(fragment) = NamedNode::new(fragment) &&
            let Ok(owner) = catalog.owner(&fragment)
        {
            return Some(owner);
        }
        if let Some(location) = &issue.location {
            let file = location.file.trim_start_matches("./");
            if let Some(owner) = catalog.sources.get(file) {
                return NamedNode::new(owner).ok();
            }
        }
        if let Some((owner, _)) = catalog.subjects.get(&issue.reference) {
            return NamedNode::new(owner).ok();
        }
        catalog
            .pages
            .contains_key(&issue.reference)
            .then(|| NamedNode::new(&issue.reference).ok())
            .flatten()
    }
}
