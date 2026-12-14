//! Search metadata comes from the pinned page and publication definitions.
use {
    super::{
        catalog::{Catalog, Page},
        repository_area::Area,
        social_card,
    },
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

pub(super) struct Metadata {
    base:        Option<url::Url>,
    description: Option<Term>,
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
        Ok(Self { base, description })
    }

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
                &social_card::write(stage, base, project, title, files).await?,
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
        stage: &Path,
        catalog: &Catalog,
        repository_area: Option<&Area>,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let Some(base) = &self.base else {
            return Ok(())
        };
        let sitemap = Self::sitemap(base, catalog, repository_area)?;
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
        async_fs_io::write_bytes(stage.join("robots.txt"), robots.as_bytes())
            .await?;
        files.push("robots.txt".into());
        Ok(())
    }

    fn sitemap(
        base: &url::Url,
        catalog: &Catalog,
        repository_area: Option<&Area>,
    ) -> Result<Option<String>> {
        let pages = catalog
            .pages
            .values()
            .filter(|page| !page.asset && !page.noindex);
        let mut entries = String::new();
        // bounded: the catalog admits at most 256 pages, plus five repository
        // routes.
        for page in pages {
            Self::sitemap_entry(base, &page.route, &mut entries)?;
        }
        if let Some(area) = repository_area {
            Self::sitemap_entry(base, Area::ROUTE, &mut entries)?;
            for topic in area.topics() {
                Self::sitemap_entry(base, &topic.route(), &mut entries)?;
            }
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
