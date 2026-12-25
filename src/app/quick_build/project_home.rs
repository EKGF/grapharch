//! A project home page: an authored Markdown page that claims the website
//! root (`permalink: /`) takes the home page from the README. The Markdown
//! pages in its folder are the project's pages: they become the first
//! entries of the header, before the generated chapters, and the README
//! becomes the Documentation chapter's landing page.
use {
    super::quads::quad,
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        chapter::ChapterIri,
        dataset::{Dataset, Stage},
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{Literal, NamedNode, Term},
    serde::Deserialize,
    std::path::{Path, PathBuf},
    tokio::io::{AsyncRead, AsyncReadExt},
};

const PROCESSOR: &str = "urn:grapharch:quick-project-home";
/// Where the README is published when a project page is the home page.
pub(super) const README_ROUTE: &str = "readme/";
/// Most project pages in the header.
const MAX_PAGES: usize = 16;
/// Most bytes read to find a page's frontmatter.
const MAX_FRONTMATTER: usize = 64 * 1024;

#[derive(Default, Deserialize)]
struct Frontmatter {
    permalink: Option<String>,
}

/// The project home page and its folder's pages, source-relative.
pub(super) struct ProjectHome {
    // bounded: MAX_PAGES.
    pages: Vec<String>,
}

impl ProjectHome {
    /// Find the one authored page, other than a root README or index page,
    /// that claims the website root.
    pub(super) async fn find(
        root: &Path,
        files: &[PathBuf],
    ) -> Result<Option<Self>> {
        let mut homes = Vec::new();
        for path in files
            .iter()
            .filter(|path| grapharch_core::page::PageFormat::of(path).is_some())
        {
            let relative = grapharch_core::page::source_path(root, path)?;
            if !relative.contains('/') {
                continue;
            }
            if Self::claims_root(path).await? {
                homes.push(relative);
            }
        }
        let home = match homes.as_slice() {
            [] => return Ok(None),
            [home] => home.clone(),
            several => {
                bail!(
                    "several pages claim the website root with `permalink: \
                     /`: {}",
                    several.join(", ")
                )
            },
        };
        let folder = home
            .rsplit_once('/')
            .map_or("", |(folder, _)| folder)
            .to_owned();
        let mut pages = Vec::new();
        for path in files {
            let relative = grapharch_core::page::source_path(root, path)?;
            if grapharch_core::page::PageFormat::stem(&relative).is_some() &&
                relative.rsplit_once('/').map_or("", |(parent, _)| parent) ==
                    folder
            {
                ensure!(
                    pages.len() < MAX_PAGES,
                    "the project home folder {folder} has more than \
                     {MAX_PAGES} pages"
                );
                pages.push(relative);
            }
        }
        Ok(Some(Self { pages }))
    }

    async fn claims_root(path: &Path) -> Result<bool> {
        Self::claims_root_from(async_fs_io::AsyncFile::open(path).await?).await
    }

    async fn claims_root_from(source: impl AsyncRead + Unpin) -> Result<bool> {
        // bounded: only the documented frontmatter prefix, never the body.
        let mut bytes = Vec::new();
        source
            .take(MAX_FRONTMATTER as u64)
            .read_to_end(&mut bytes)
            .await?;
        let text =
            String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_FRONTMATTER)]);
        let Some(rest) = text
            .strip_prefix("---\n")
            .or_else(|| text.strip_prefix("---\r\n"))
        else {
            return Ok(false);
        };
        let Some(end) = rest.find("\n---") else {
            return Ok(false)
        };
        let frontmatter: Frontmatter =
            grapharch_core::yaml::from_str(&rest[..end]).unwrap_or_default();
        Ok(frontmatter
            .permalink
            .is_some_and(|permalink| permalink.trim_matches('/').is_empty()))
    }

    /// Place the project pages in the Project chapter, list them in the
    /// header in navigation order, and send the Documentation tab to the
    /// README.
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
                "SELECT ?page ?path ?title ?order ?route WHERE {{ {} OPTIONAL {{ {} }} }} ORDER BY ?path",
                view.pattern(
                    &format!(
                        "?page a {} ; {} ?path ; <http://purl.org/dc/terms/title> ?title ; {} ?route",
                        term("Page"),
                        term("sourcePath"),
                        term("route")
                    ),
                    0
                ),
                view.pattern(&format!("?page {} ?order", term("navigationOrder")), 1),
            ))
            .await?;
        let mut entries = Vec::new(); // bounded: MAX_PAGES.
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
            if !self.pages.iter().any(|candidate| candidate == path.value()) {
                continue;
            }
            let order = match row.get("order") {
                Some(order) => {
                    grapharch_core::validation::unsigned(
                        order,
                        "navigation order",
                    )?
                },
                None => u32::MAX,
            };
            entries.push((
                order,
                route.value().is_empty(),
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
        // The home page leads, then the other pages in navigation order.
        entries.sort_by(|a, b| (!a.1, a.0, &a.2).cmp(&(!b.1, b.0, &b.2)));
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
        let mut facts = Vec::new(); // bounded: MAX_PAGES entries.
        if !authored {
            facts.extend([
                quad(profile, "navigation", navigation.clone()),
                quad(&navigation, "type", term("Navigation")),
                quad(
                    &navigation,
                    "navigationRegion",
                    Literal::new_simple_literal("primary"),
                ),
                super::quads::title_quad(&navigation, "Project pages"),
            ]);
        }
        for (index, (_, _, title, page)) in entries.iter().enumerate() {
            facts.push(quad(
                page,
                "chapter",
                ChapterIri::project().as_named_node().clone(),
            ));
            if authored {
                continue;
            }
            let entry = grapharch_core::dataset::identity(
                "project-navigation-entry",
                &[project.as_str(), page.as_str()],
            );
            facts.extend([
                quad(&navigation, "navigationEntry", entry.clone()),
                quad(&entry, "type", term("NavigationEntry")),
                super::quads::title_quad(&entry, title),
                quad(&entry, "page", page.clone()),
                quad(&entry, "order", Literal::from(index as u32 + 1)),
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
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }

    /// Whether `relative` is the root README, which moves to
    /// [`README_ROUTE`].
    pub(super) fn moves_readme(relative: &str) -> bool {
        relative.eq_ignore_ascii_case("README.md") ||
            relative.eq_ignore_ascii_case("README.mdx")
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_FRONTMATTER, ProjectHome};

    #[tokio::test]
    async fn home_discovery_does_not_read_beyond_frontmatter_budget()
    -> anyhow::Result<()> {
        // bounded: a fixture just beyond the documented frontmatter budget.
        let mut bytes = b"---\npermalink: /\n---\n# Home\n".to_vec();
        bytes.resize(MAX_FRONTMATTER + 4096, b'x');
        let mut source = std::io::Cursor::new(bytes);
        assert!(ProjectHome::claims_root_from(&mut source).await?);
        assert_eq!(source.position(), MAX_FRONTMATTER as u64);
        Ok(())
    }
}
