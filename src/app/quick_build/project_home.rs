//! A project home page: an authored Markdown page that claims the website
//! root (`permalink: /`) takes the home page from the README. The Markdown
//! pages in its folder are the project's pages. The site title in the header
//! leads to the home page; the others become the first entries of the menu,
//! before the generated chapters. The README becomes the Documentation
//! chapter's landing page.
use {
    super::subproject::HomeClaims,
    anyhow::Result,
    grapharch_core::{
        chapter::ChapterIri,
        dataset::{Dataset, Stage},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        limits::NAVIGATION_ENTRIES,
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentor_support::quads::quad,
    oxrdf::{Literal, NamedNode, Term},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
};

const PROCESSOR: &str = "urn:grapharch:quick-project-home";
/// Where the README is published when a project page is the home page.
pub(super) const README_ROUTE: &str = "readme/";

/// The project home page and its folder's pages, source-relative.
pub(super) struct ProjectHome {
    // bounded: the discovery source budget.
    pages: BTreeSet<String>,
}

impl ProjectHome {
    /// Find the authored page in a folder that claims the website root.
    pub(super) fn find(
        root: &Path,
        files: &[PathBuf],
        claims: &HomeClaims<'_>,
    ) -> Result<Option<Self>> {
        // Of several, this one is published: see `PageAddresses`.
        let Some((_, home)) = claims
            .own
            .iter()
            .min()
            .filter(|(_, home)| home.contains('/'))
        else {
            return Ok(None);
        };
        let folder = home
            .rsplit_once('/')
            .map_or("", |(folder, _)| folder)
            .to_owned();
        let mut pages = BTreeSet::new(); // bounded: as the type.
        for path in files {
            let relative = grapharch_core::page::source_path(root, path)?;
            if grapharch_core::page::PageFormat::stem(&relative).is_some() &&
                relative.rsplit_once('/').map_or("", |(parent, _)| parent) ==
                    folder
            {
                pages.insert(relative);
            }
        }
        Ok(Some(Self { pages }))
    }

    /// Place the project pages in the Project chapter, list all but the home
    /// page and the hidden ones in the header in navigation order, and send
    /// the Documentation tab to the README.
    pub(super) async fn bind(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        profile: &NamedNode,
    ) -> Result<()> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT ?page ?path ?title ?route WHERE {{ {} }} ORDER BY ?path",
                view.pattern(
                    &format!(
                        "?page a {} ; {} ?path ; <http://purl.org/dc/terms/title> ?title ; {} ?route",
                        term("Page"),
                        term("sourcePath"),
                        term("route")
                    ),
                    0
                ),
            ))
            .await?;
        let mut entries = Vec::new(); // bounded: the pages of one folder.
        let mut readme = false;
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(page),
                Term::Literal(path),
                Term::Literal(title),
                Term::Literal(route),
            ) = (
                &row["page"],
                &row["path"],
                &row["title"],
                &row["route"],
            )
            else {
                continue;
            };
            readme |= route.value() == README_ROUTE;
            if !self.pages.contains(path.value()) {
                continue;
            }
            let default =
                grapharch_core::page::default_navigation_order(route.value())
                    .to_string();
            let order = view
                .page_setting(
                    page,
                    "navigationOrder",
                    Some(&default),
                    |order| {
                        grapharch_core::validation::unsigned(
                            order,
                            "navigation order",
                        )
                        .ok()
                    },
                )
                .await?
                .unwrap_or(u32::MAX);
            let hidden = view
                .page_setting(
                    page,
                    "navigationHidden",
                    Some("false"),
                    grapharch_core::validation::boolean,
                )
                .await?
                .unwrap_or(false);
            // The site title already leads to the home page.
            let unlisted = hidden || route.value().is_empty();
            entries.push((
                order,
                unlisted,
                title.value().to_owned(),
                page.clone(),
            ));
        }
        // A profile that declares its own primary navigation keeps it.
        let mut declared = dataset
            .select(format!(
                "SELECT ?navigation WHERE {{ {} {} }} LIMIT 1",
                view.pattern(
                    &format!("{profile} {} ?navigation", term("navigation")),
                    2
                ),
                view.pattern(
                    &format!(
                        "?navigation {} \"primary\"",
                        term("navigationRegion")
                    ),
                    3
                ),
            ))
            .await?;
        let authored = declared.next().await?.is_some();
        entries.sort_by(|a, b| (a.0, &a.2).cmp(&(b.0, &b.2)));
        let listed =
            entries.iter().filter(|(_, unlisted, ..)| !unlisted).count();
        let navigation =
            grapharch_core::dataset::identity("project-navigation", &[
                project.as_str()
            ]);
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                "quick-project-home-v1",
                Stage::Document,
            )
            .await?;
        let mut facts = Vec::new(); // bounded: the pages of one folder.
        if !authored && listed > 0 {
            facts.extend([
                quad(profile, "navigation", navigation.clone()),
                quad(&navigation, "type", term("Navigation")),
                quad(
                    &navigation,
                    "navigationRegion",
                    Literal::new_simple_literal("primary"),
                ),
                grapharch_documentor_support::quads::title_quad(
                    &navigation,
                    "Project pages",
                ),
            ]);
        }
        let mut index = 0;
        for (_, unlisted, title, page) in &entries {
            facts.push(quad(
                page,
                "chapter",
                ChapterIri::project().as_named_node().clone(),
            ));
            if authored || *unlisted || index >= NAVIGATION_ENTRIES {
                continue;
            }
            index += 1;
            let entry = grapharch_core::dataset::identity(
                "project-navigation-entry",
                &[project.as_str(), page.as_str()],
            );
            facts.extend([
                quad(&navigation, "navigationEntry", entry.clone()),
                quad(&entry, "type", term("NavigationEntry")),
                grapharch_documentor_support::quads::title_quad(&entry, title),
                quad(&entry, "page", page.clone()),
                quad(&entry, "order", Literal::from(index as u32)),
            ]);
        }
        if readme {
            let shortcut =
                grapharch_core::dataset::identity("section-shortcut", &[
                    project.as_str(),
                    ChapterIri::documentation().as_str(),
                ]);
            facts.extend([
                quad(&shortcut, "type", term("ChapterShortcut")),
                quad(
                    &shortcut,
                    "chapter",
                    ChapterIri::documentation().as_named_node().clone(),
                ),
                quad(
                    &shortcut,
                    "editionRoute",
                    Literal::new_simple_literal(README_ROUTE),
                ),
            ]);
        }
        let result: Result<()> = async {
            for fact in facts {
                stream.write(fact).await?;
            }
            if !authored && listed > NAVIGATION_ENTRIES {
                Observer {
                    project:   project.as_str(),
                    processor: PROCESSOR,
                    source:    project.as_str(),
                }
                .contribute(&mut stream, project, self.left_out(listed))
                .await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }

    /// The issue of a header without room for all `pages` beside the home page.
    fn left_out(&self, pages: usize) -> Diagnostic {
        let folder = self
            .pages
            .first()
            .and_then(|page| page.rsplit_once('/'))
            .map_or("", |(folder, _)| folder);
        Diagnostic::new(
            Severity::Warning,
            "project-pages-not-in-header",
            format!(
                "the header lists the first {NAVIGATION_ENTRIES} of the \
                 {pages} other pages in the folder of the project home page; \
                 the rest are published without a place in it"
            ),
            folder,
        )
        .at(SourceLocation::file(folder))
        .suggest(
            "Move pages to a folder of their own, or give those that belong \
             in the header a lower nav_order",
        )
    }

    /// Whether `relative` is the root README, which moves to
    /// [`README_ROUTE`].
    pub(super) fn moves_readme(relative: &str) -> bool {
        relative.eq_ignore_ascii_case("README.md") ||
            relative.eq_ignore_ascii_case("README.mdx")
    }
}
