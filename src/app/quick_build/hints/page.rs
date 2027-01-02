//! What the home page states about the website in its frontmatter.
use {
    super::files::HintPlace,
    anyhow::Result,
    async_trait::async_trait,
    grapharch_collectors_markdown::{Exclusion, PageHead, SiteFrontmatter},
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        SourceRole,
        dataset::identity,
        namespace::term,
        page::{self, PageFormat},
        site_issue::SiteIssue,
        source_discovery::exclusions::SourceExclusions,
        source_file::{SourceFile, SourceRoot},
        source_walk::SourceWalk,
        website_address::WebsiteAddress,
        writer::ContributionStream,
    },
    grapharch_documentor_support::quads,
    oxrdf::{Literal, Quad},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
};

/// The part of the frontmatter that is about the website.
const SITE: &str = "grapharch: site";

/// The home page's statements, as those of one site overlay.
pub(super) struct SitePage {
    project:   String,
    processor: String,
    file:      SourceFile,
    site:      SiteFrontmatter,
}

/// The pages that state something about the website.
#[derive(Default)]
pub(super) struct SitePages {
    /// The home page, which any page can ask to be.
    // bounded: the source budget.
    pub(super) homes: Vec<super::files::HintFile>,
    /// What other pages state, and mistakes.
    // bounded: as above.
    pub(super) issues: Vec<SiteIssue>,
}

impl SitePages {
    /// The pages of `source` that a build publishes, of which `home` is the
    /// home page when another tool names it.
    pub(super) async fn read(
        source: &Path,
        names: &SourceRoot,
        exclusions: SourceExclusions,
        output: PathBuf,
        home: Option<&str>,
    ) -> Result<Self> {
        let mut found = Self::default();
        let mut repositories =
            super::super::definitions::NestedRepositories::of(source);
        let mut projects = super::super::subproject::Subprojects::of(source);
        let pages =
            SourceWalk::new(source, |path| PageFormat::of(path).is_some())
                .skipping(output)
                .with_exclusions(exclusions)
                .select()
                .await?
                .files;
        for path in pages {
            let head = PageHead::read(&path).await?;
            let Some(site) = head.site() else { continue };
            if repositories.hold(&path).await? {
                continue;
            }
            let file = names.file(&path);
            let relative = page::source_path(source, &path)?;
            // A permalink that is no address is the collector's to report.
            let is_home = match home {
                Some(home) => relative == home,
                None => {
                    page::route(&relative, head.permalink())
                        .is_ok_and(|route| route.is_empty())
                },
            };
            if !is_home {
                found.issues.push(SiteIssue::UnusableHint {
                    file:     file.name().to_owned(),
                    property: SITE.to_owned(),
                    reason:   "it counts only on the home page, such as \
                               README.md or index.md in the source directory"
                        .to_owned(),
                });
                continue;
            }
            // It is the home page of the website of an example, for example.
            if home.is_none() && projects.folder(&path).await?.is_some() {
                continue;
            }
            match site {
                Ok(site) => {
                    found.homes.push(super::files::HintFile {
                        file,
                        place: HintPlace::Page,
                        site: Some(site),
                        part: None,
                    });
                },
                Err(error) => {
                    found.issues.push(SiteIssue::UnreadableHints {
                        file:   file.name().to_owned(),
                        reason: format!("{SITE}: {error:#}"),
                    });
                },
            }
        }
        Ok(found)
    }
}

impl SitePage {
    pub(super) fn new(
        project: &str,
        processor: &str,
        file: SourceFile,
        site: SiteFrontmatter,
    ) -> Self {
        Self {
            project: project.to_owned(),
            processor: processor.to_owned(),
            file,
            site,
        }
    }

    fn quads(&self) -> Vec<Quad> {
        let node = identity("site-frontmatter", &[
            &self.project,
            &self.processor,
            self.file.name(),
        ]);
        let mut quads = vec![quads::quad(&node, "type", term("SiteOverlay"))]; // bounded: one page's frontmatter.
        if let Some(title) = &self.site.title {
            quads.push(quads::title_quad(&node, title));
        }
        if let Some(url) = &self.site.url {
            quads.push(WebsiteAddress::statement(&node, url));
        }
        for exclusion in &self.site.exclude {
            let (property, value) = match exclusion {
                Exclusion::Path(path) => ("excludeSourcePath", path),
                Exclusion::Pattern(glob) => ("excludeSourcePattern", glob),
            };
            quads.push(quads::quad(
                &node,
                property,
                Literal::new_simple_literal(value),
            ));
        }
        quads
    }
}

#[async_trait]
impl Collector for SitePage {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    self.file.name(),
            describes: Described::File(self.file.clone()),
        })
    }

    fn role(&self) -> SourceRole { SourceRole::Definition }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut hash = Sha256::new();
        for quad in self.quads() {
            hash.update(quad.to_string().as_bytes());
            stream.write(quad).await?;
        }
        Ok(format!(
            "site-frontmatter-v1:{}",
            hex::encode(hash.finalize())
        ))
    }
}
