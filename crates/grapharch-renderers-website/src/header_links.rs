//! Ordered header links: those of the nearest theme declaring any, such as a
//! house theme's organization links, then the profile's own project links.
use {
    super::{
        site_base::SiteBases,
        site_chrome::ChromeSources,
        site_link::{HEADER_SCHEMES, SiteLink},
    },
    anyhow::{Result, ensure},
    grapharch_render_engine::{markup::html_escape, model::Plan},
    oxrdf::{NamedNode, Term},
};

pub(super) struct Links(Vec<(u32, String, SiteLink)>);

impl Links {
    pub async fn read(
        plan: &Plan,
        sources: &ChromeSources,
        bases: &SiteBases,
    ) -> Result<Self> {
        let mut links = match sources.nearest_theme(plan, "headerLink").await? {
            Some(theme) => Self::declared(plan, theme, bases).await?,
            None => Vec::new(),
        };
        links.extend(Self::declared(plan, sources.profile(), bases).await?);
        ensure!(
            links.len() <= 16,
            "website header exceeds sixteen links"
        );
        Ok(Self(links))
    }

    /// The links a single subject, such as a `ga:Umbrella`, declares.
    pub async fn of(
        plan: &Plan,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Self> {
        Ok(Self(Self::declared(plan, subject, bases).await?))
    }

    /// Links to `anchors` of the page itself, each with its label.
    pub fn to_anchors(anchors: &[(String, String)]) -> Self {
        Self(
            (0..)
                .zip(anchors)
                .map(|(order, (label, anchor))| {
                    (order, label.clone(), SiteLink::anchor(anchor))
                })
                .collect(),
        )
    }

    /// Whether the header has any link.
    pub fn is_empty(&self) -> bool { self.0.is_empty() }

    async fn declared(
        plan: &Plan,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Vec<(u32, String, SiteLink)>> {
        let mut rows = plan.source.objects(subject, "headerLink").await?;
        // bounded: a website header permits at most sixteen project links.
        let mut links = Vec::new();
        while let Some(row) = rows.next().await? {
            ensure!(
                links.len() < 16,
                "website header exceeds sixteen project links"
            );
            let Term::NamedNode(link) = &row["value"] else {
                anyhow::bail!("header link must be an identified resource")
            };
            let predicate =
                NamedNode::new_unchecked("http://purl.org/dc/terms/title");
            let Some(Term::Literal(label)) =
                plan.source.optional_by(link, &predicate).await?
            else {
                anyhow::bail!("header link requires a title literal");
            };
            let label = label.value().to_owned();
            ensure!(
                !label.trim().is_empty(),
                "header link title must not be empty"
            );
            let url = SiteLink::authored(
                &plan.source.text(link, "url").await?,
                HEADER_SCHEMES,
                "header link",
                bases,
            )?;
            let order = grapharch_core::validation::unsigned(
                &plan.source.optional(link, "order").await?.ok_or_else(
                    || anyhow::anyhow!("header link requires order"),
                )?,
                "header link order",
            )?;
            ensure!(
                !links.iter().any(|(existing, _, _)| *existing == order),
                "header links require distinct orders"
            );
            links.push((order, label, url));
        }
        links.sort_by_key(|(order, _, _)| *order);
        Ok(links)
    }

    pub fn html(&self, prefix: &str) -> String {
        let mut html = String::new();
        for (_, label, url) in &self.0 {
            html.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                html_escape(&url.href(prefix)),
                html_escape(label)
            ));
        }
        html
    }
}
