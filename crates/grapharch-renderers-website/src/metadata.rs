//! Search metadata comes from the pinned page and publication definitions.
use {
    super::{
        catalog::{Catalog, Page},
        repository_area::Area,
        social_card::SocialCards,
    },
    anyhow::{Result, ensure},
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

pub(super) struct Metadata {
    base:        Option<url::Url>,
    description: Option<Term>,
    cards:       SocialCards,
}
impl Metadata {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let base =
            match plan.source.optional(&plan.target, "thisVersion").await? {
                None => None,
                Some(Term::NamedNode(value)) => {
                    let url = url::Url::parse(value.as_str())?;
                    ensure!(
                        matches!(url.scheme(), "https" | "http") &&
                            url.host_str().is_some() &&
                            url.username().is_empty() &&
                            url.password().is_none() &&
                            url.query().is_none() &&
                            url.fragment().is_none() &&
                            url.path().ends_with('/'),
                        "website thisVersion must be an absolute HTTP(S) \
                         directory IRI without credentials/query/fragment"
                    );
                    Some(url)
                },
                _ => anyhow::bail!("website thisVersion must be an IRI"),
            };
        let description = plan
            .source
            .optional_by(
                &plan.project,
                &NamedNode::new_unchecked(
                    "http://purl.org/dc/terms/description",
                ),
            )
            .await?;
        Ok(Self { base, description, cards: SocialCards::default() })
    }

    /// Wait until the social card of every page is written.
    pub async fn finish(&self) -> Result<()> { self.cards.finish().await }

    pub async fn head(
        &self,
        plan: &Plan,
        project: &str,
        page: &Page,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<String> {
        let mut head = self
            .route_head(
                project,
                &page.title,
                &page.route,
                None,
                stage,
                files,
            )
            .await?;
        if let Some(description) = plan
            .source
            .optional_by(
                &page.id,
                &NamedNode::new_unchecked(
                    "http://purl.org/dc/terms/description",
                ),
            )
            .await?
            .or_else(|| self.description.clone())
        {
            let Term::Literal(value) = description else {
                anyhow::bail!("page description must be a literal")
            };
            ensure!(
                !value.value().trim().is_empty() && value.value().len() <= 2048,
                "page description must contain 1–2048 bytes"
            );
            Self::append_description(&mut head, value.value());
        }
        if page.noindex {
            head.push_str("<meta name=\"robots\" content=\"noindex,follow\">");
        }
        Ok(head)
    }

    pub(super) async fn route_head(
        &self,
        project: &str,
        title: &str,
        route: &str,
        description: Option<&str>,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<String> {
        let mut head = format!(
            "<meta property=\"og:type\" content=\"website\"><meta \
             property=\"og:title\" content=\"{}\"><meta \
             property=\"og:site_name\" content=\"{}\">",
            esc(title),
            esc(project)
        );
        if let Some(base) = &self.base {
            let canonical = esc(base.join(route)?.as_str());
            head.push_str(&format!(
                "<link rel=\"canonical\" href=\"{canonical}\"><meta \
                 property=\"og:url\" content=\"{canonical}\">"
            ));
            head.push_str(
                &self.cards.write(stage, base, project, title, files).await?,
            );
        }
        if let Some(description) = description {
            Self::append_description(&mut head, description);
        }
        Ok(head)
    }

    fn append_description(head: &mut String, description: &str) {
        let value = esc(description);
        head.push_str(&format!(
            "<meta name=\"description\" content=\"{value}\"><meta \
             property=\"og:description\" content=\"{value}\">"
        ));
    }

    pub async fn indexes(
        &self,
        plan: &Plan,
        stage: &Path,
        catalog: &Catalog,
        repository_area: Option<&Area>,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let Some(base) = &self.base else {
            return Ok(())
        };
        let specifications = Self::specifications(plan, base, catalog).await?;
        let sitemap =
            Self::sitemap(base, catalog, repository_area, &specifications)?;
        if let Some(sitemap) = &sitemap {
            async_fs_io::write_bytes(
                stage.join("sitemap.xml"),
                sitemap.as_bytes(),
            )
            .await?;
            files.push("sitemap.xml".into());
        }
        if catalog
            .pages
            .values()
            .any(|page| page.asset && page.route == "robots.txt")
        {
            // An authored robots.txt is published as-is from the source.
            return Ok(());
        }
        let mut robots = String::from("User-agent: *\nAllow: /\n");
        if sitemap.is_some() {
            robots.push_str(&format!(
                "Sitemap: {}\n",
                base.join("sitemap.xml")?
            ));
        }
        for route in &specifications {
            robots.push_str(&format!(
                "Sitemap: {}\n",
                base.join(&format!("{route}sitemap.xml"))?
            ));
        }
        async_fs_io::write_bytes(stage.join("robots.txt"), robots.as_bytes())
            .await?;
        files.push("robots.txt".into());
        Ok(())
    }

    async fn specifications(
        plan: &Plan,
        base: &url::Url,
        catalog: &Catalog,
    ) -> Result<std::collections::BTreeSet<String>> {
        // Bounded by the project's registered targets.
        let mut routes = std::collections::BTreeSet::new();
        let mut targets = plan.source.objects(&plan.project, "target").await?;
        while let Some(row) = targets.next().await? {
            let Term::NamedNode(target) = &row["value"] else {
                anyhow::bail!("publication target must be an IRI");
            };
            let Some(location) =
                plan.source.optional(target, "publicationUrl").await?
            else {
                continue;
            };
            let Term::NamedNode(location) = location else {
                anyhow::bail!("ga:publicationUrl must be an IRI");
            };
            let destination = plan.source.text(target, "destination").await?;
            let route = format!("{destination}/");
            let sitemap = format!("{route}sitemap.xml");
            let entry = format!("{route}index.html");
            if base.join(&route)?.as_str() == location.as_str() &&
                [&sitemap, &entry].into_iter().all(|artifact| {
                    catalog
                        .routes
                        .get(artifact)
                        .is_some_and(|id| catalog.pages[id].asset)
                })
            {
                routes.insert(route);
            }
        }
        Ok(routes)
    }

    fn sitemap(
        base: &url::Url,
        catalog: &Catalog,
        repository_area: Option<&Area>,
        specifications: &std::collections::BTreeSet<String>,
    ) -> Result<Option<String>> {
        let pages = catalog
            .pages
            .values()
            .filter(|page| !page.asset && !page.noindex);
        let mut entries = String::new();
        // bounded: the catalog admits WEBSITE_MAX_PAGES, plus five repository
        // routes.
        for page in pages {
            Self::sitemap_entry(base, &page.route, &mut entries)?;
        }
        if let Some(area) = repository_area {
            Self::sitemap_entry(base, area.route.overview(), &mut entries)?;
            for topic in area.topics() {
                Self::sitemap_entry(
                    base,
                    area.route.topic(topic),
                    &mut entries,
                )?;
            }
        }
        for route in specifications {
            Self::sitemap_entry(base, route, &mut entries)?;
        }
        if entries.is_empty() {
            return Ok(None);
        }
        Ok(Some(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{entries}</urlset>"
        )))
    }

    fn sitemap_entry(
        base: &url::Url,
        route: &str,
        entries: &mut String,
    ) -> Result<()> {
        entries.push_str(&format!(
            "<url><loc>{}</loc></url>",
            esc(base.join(route)?.as_str()),
        ));
        Ok(())
    }
}
