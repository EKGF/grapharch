//! The place of a page that names its parent with `parent` in its front
//! matter: beneath the page with that title. Without one such page it keeps
//! the place that its folder gives it, and the mistake is reported.
use {
    super::{Catalog, Page},
    anyhow::Result,
    grapharch_core::{
        page::is_generated,
        site_issue::{ParentProblem, SiteIssue},
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// The pages of a website by title.
struct Titles<'a> {
    // bounded: the website's pages.
    pages: BTreeMap<String, Vec<&'a Page>>,
}

/// What a stated parent leads to.
struct Stated {
    parent:  Option<NamedNode>,
    problem: Option<ParentProblem>,
}

impl<'a> Titles<'a> {
    fn new(pages: impl Iterator<Item = &'a Page>) -> Self {
        let mut titles: BTreeMap<String, Vec<_>> = BTreeMap::new();
        for page in pages.filter(|page| !page.asset) {
            titles
                .entry(page.title.to_lowercase())
                .or_default()
                .push(page);
        }
        Self { pages: titles }
    }

    /// The parent of `page` with the title `stated`: the only other page that
    /// has it, or the only one apart from upper and lower case. A page that
    /// an author writes goes before one that GraphArch makes.
    fn parent(&self, page: &Page, stated: &str) -> Stated {
        let mut candidates: Vec<_> = self
            .pages
            .get(&stated.to_lowercase())
            .into_iter()
            .flatten()
            .filter(|candidate| candidate.id != page.id)
            .collect();
        for preferred in [
            |candidate: &Page, stated: &str| candidate.title == stated,
            |candidate: &Page, _: &str| !is_generated(&candidate.id),
        ] {
            if candidates.iter().any(|page| preferred(page, stated)) {
                candidates.retain(|page| preferred(page, stated));
            }
        }
        match candidates.as_slice() {
            [] => {
                Stated {
                    parent:  None,
                    problem: Some(ParentProblem::Missing),
                }
            },
            [parent] => {
                Stated {
                    parent:  Some(parent.id.clone()),
                    problem: (parent.title != stated).then(|| {
                        ParentProblem::OtherCase(parent.title.clone())
                    }),
                }
            },
            several => {
                // bounded: the website's pages.
                let mut files: Vec<_> =
                    several.iter().map(|page| page.source.clone()).collect();
                files.sort();
                Stated {
                    parent:  None,
                    problem: Some(ParentProblem::Several(files)),
                }
            },
        }
    }
}

impl Catalog {
    /// Place each page that states its parent beneath that page. Call it
    /// after `adopt`, so that every other parent is a published page.
    pub(super) fn place_beneath_parents(
        &mut self,
        target: &NamedNode,
    ) -> Result<()> {
        let titles = Titles::new(self.pages.values());
        // bounded: the website's pages.
        let mut stated: BTreeMap<String, (NamedNode, Option<NamedNode>)> =
            BTreeMap::new();
        let mut problems = Vec::new(); // bounded: as `stated`.
        for (id, page) in &self.pages {
            let Some(title) = &page.parent_title else {
                continue
            };
            let Stated { parent, problem } = titles.parent(page, title);
            if let Some(problem) = problem {
                problems.push((id.clone(), problem));
            }
            if let Some(parent) = parent {
                stated.insert(id.clone(), (parent, page.parent.clone()));
            }
        }
        for (id, (parent, _)) in &stated {
            if let Some(page) = self.pages.get_mut(id) {
                page.parent = Some(parent.clone());
            }
        }
        // Folders have no cycles, so each cycle has a page that states its
        // parent. That page keeps the place that its folder gives it.
        while let Some(id) = self.page_in_cycle(&stated) {
            let Some((_, folder)) = stated.remove(&id) else {
                break
            };
            if let Some(page) = self.pages.get_mut(&id) {
                page.parent = folder;
            }
            problems.push((id, ParentProblem::Beneath));
        }
        for (id, problem) in problems {
            let page = &self.pages[&id];
            let issue = SiteIssue::StatedParent {
                path: page.source.clone(),
                parent: page.parent_title.clone().unwrap_or_default(),
                problem,
            };
            self.issues.report(issue.diagnostic(target))?;
        }
        Ok(())
    }

    /// The first page of `stated` that is beneath itself.
    fn page_in_cycle<T>(&self, stated: &BTreeMap<String, T>) -> Option<String> {
        stated
            .keys()
            .find(|id| {
                // bounded: the website's pages.
                let mut visited = BTreeSet::new();
                let mut current = id.as_str();
                while let Some(parent) = self
                    .pages
                    .get(current)
                    .and_then(|page| page.parent.as_ref())
                {
                    if parent.as_str() == id.as_str() {
                        return true;
                    }
                    if !visited.insert(parent.as_str()) {
                        return false;
                    }
                    current = parent.as_str();
                }
                false
            })
            .cloned()
    }
}
