//! Search metadata comes from the pinned page and publication definitions.
use {
    super::{
        catalog::{Catalog, Page},
        repository_area::Area,
        social_card::SocialCards,
    },
    anyhow::{Result, ensure},
    grapharch_core::website_address::WebsiteAddress,
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const DESCRIPTION: &str = "http://purl.org/dc/terms/description";

/// What a page is called, and what its social preview says.
pub(super) struct Titles<'a> {
    page: &'a str,
    card: &'a str,
}

impl<'a> From<&'a str> for Titles<'a> {
    fn from(title: &'a str) -> Self { Self { page: title, card: title } }
}

pub(super) struct Metadata {
    base:        Option<url::Url>,
    description: Option<Term>,
    cards:       SocialCards,
}
impl Metadata {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let base =
            WebsiteAddress::read(&plan.source, &plan.project, &plan.target)
                .await?
                .canonical()
                .map(|address| AsRef::<url::Url>::as_ref(address).clone());
        let description = plan
            .source
            .optional_by(
                &plan.project,
                &NamedNode::new_unchecked(DESCRIPTION),
            )
            .await?;
        Ok(Self { base, description, cards: SocialCards::default() })
    }

    /// Wait until the social card of every page is written.
    pub async fn finish(&self) -> Result<()> { self.cards.finish().await }

    pub async fn head(
        &self,
        plan: &Plan,
        catalog: &Catalog,
        project: &str,
        page: &Page,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<String> {
        // Thousands of things would need as many images, which are most of
        // what a small page takes. Those of one class share the image of
        // their class.
        let class = page
            .parent
            .as_ref()
            .and_then(|class| catalog.pages.get(class.as_str()));
        let card = match class {
            Some(class)
                if plan.source.has_type(&page.id, "ThingPage").await? =>
            {
                &class.title
            },
            _ => &page.title,
        };
        let mut head = self
            .route_head(
                project,
                Titles { page: &page.title, card },
                &page.route,
                None,
                stage,
                files,
            )
            .await?;
        // The page's own file states one that fits. Another file describes the
        // resource that the page is about, at any length.
        let description = plan
            .source
            .page_values(&page.id, &NamedNode::new_unchecked(DESCRIPTION))
            .await?
            .into_iter()
            .find(Self::fits)
            .or_else(|| self.description.clone());
        if let Some(description) = description {
            let Term::Literal(value) = &description else {
                anyhow::bail!("the project's dct:description must be a literal")
            };
            ensure!(
                Self::fits(&description),
                "the project's dct:description must contain 1–2048 bytes"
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
        title: impl Into<Titles<'_>>,
        route: &str,
        description: Option<&str>,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<String> {
        let title = title.into();
        let mut head = format!(
            "<meta property=\"og:type\" content=\"website\"><meta \
             property=\"og:title\" content=\"{}\"><meta \
             property=\"og:site_name\" content=\"{}\">",
            esc(title.page),
            esc(project)
        );
        if let Some(base) = &self.base {
            let canonical = esc(base.join(route)?.as_str());
            head.push_str(&format!(
                "<link rel=\"canonical\" href=\"{canonical}\"><meta \
                 property=\"og:url\" content=\"{canonical}\">"
            ));
            head.push_str(
                &self
                    .cards
                    .write(stage, base, project, title.card, files)
                    .await?,
            );
        }
        if let Some(description) = description {
            Self::append_description(&mut head, description);
        }
        Ok(head)
    }

    /// Whether a search result can show `description`.
    fn fits(description: &Term) -> bool {
        matches!(
            description,
            Term::Literal(text)
                if !text.value().trim().is_empty() &&
                    text.value().len() <= 2048
        )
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
        // In the order of the routes: the catalog has its pages in the order
        // of their identifiers, which tells a reader nothing.
        // bounded: the catalog admits WEBSITE_MAX_PAGES, plus five repository
        // routes.
        let mut routes: std::collections::BTreeSet<&str> = catalog
            .pages
            .values()
            .filter(|page| !page.asset && !page.noindex)
            .map(|page| page.route.as_ref())
            .collect();
        if let Some(area) = repository_area {
            routes.insert(area.route.overview());
            routes.extend(area.topics().map(|topic| area.route.topic(topic)));
        }
        routes.extend(specifications.iter().map(String::as_str));
        let mut entries = String::new();
        for route in routes {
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
