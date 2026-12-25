//! Search metadata for a specification with an explicitly deployed HTML URL.
use {
    anyhow::{Result, bail, ensure},
    grapharch_core::publication_url::PublicationUrl,
    grapharch_render_engine::{
        markup::html_escape as esc,
        model::Plan,
        page_route::PageRoute,
        social_card::SocialCards,
    },
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

pub(super) struct SearchMetadata {
    base:        url::Url,
    description: Option<String>,
    urls:        String,
    cards:       SocialCards,
}

impl SearchMetadata {
    pub(super) async fn read(plan: &Plan) -> Result<Option<Self>> {
        let base =
            match plan.source.optional(&plan.target, "publicationUrl").await? {
                None => return Ok(None),
                Some(Term::NamedNode(url)) => {
                    PublicationUrl::try_new(url.as_str())?
                },
                Some(_) => bail!("ga:publicationUrl must be an IRI"),
            };
        let description = match plan
            .source
            .optional_by(
                &plan.target,
                &NamedNode::new_unchecked(
                    "http://purl.org/dc/terms/description",
                ),
            )
            .await?
        {
            None => None,
            Some(Term::Literal(value)) => {
                let value = value.value().trim();
                ensure!(
                    !value.is_empty() && value.len() <= 2048,
                    "specification description must contain 1–2048 bytes"
                );
                Some(value.to_owned())
            },
            Some(_) => bail!("specification description must be a literal"),
        };
        Ok(Some(Self {
            base: url::Url::parse(base.as_str())?,
            description,
            urls: String::new(),
            cards: SocialCards::default(),
        }))
    }

    pub(super) async fn page(
        &mut self,
        stage: &Path,
        files: &mut Vec<String>,
        specification: &str,
        title: &str,
        route: &PageRoute,
    ) -> Result<String> {
        let canonical = match route {
            PageRoute::Home => self.base.clone(),
            PageRoute::Page(slug) => self.base.join(&format!("{slug}/"))?,
        };
        let canonical = esc(canonical.as_str());
        self.urls
            .push_str(&format!("<url><loc>{canonical}</loc></url>"));
        let mut head = format!(
            "<link rel=\"canonical\" href=\"{canonical}\"><meta \
             property=\"og:url\" content=\"{canonical}\"><meta \
             property=\"og:type\" content=\"website\"><meta \
             property=\"og:title\" content=\"{}\"><meta \
             property=\"og:site_name\" content=\"{}\">",
            esc(title),
            esc(specification),
        );
        if let Some(description) = &self.description {
            let description = esc(description);
            head.push_str(&format!(
                "<meta name=\"description\" content=\"{description}\"><meta \
                 property=\"og:description\" content=\"{description}\">"
            ));
        }
        head.push_str(
            &self
                .cards
                .write(stage, &self.base, specification, title, files)
                .await?,
        );
        Ok(head)
    }

    /// Write the sitemap, and wait until the social card of every page is
    /// written.
    pub(super) async fn finish(
        self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        self.cards.finish().await?;
        if self.urls.is_empty() {
            return Ok(());
        }
        // The renderer bounds the number of specification pages.
        let sitemap = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{}</urlset>", self.urls);
        async_fs_io::write_bytes(stage.join("sitemap.xml"), sitemap.as_bytes())
            .await?;
        files.push("sitemap.xml".to_owned());
        Ok(())
    }
}
