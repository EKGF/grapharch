//! The parent site that a website belongs to (`ga:Umbrella`): its identity,
//! links and partner marks, in a strip above the site's own bar. The
//! profile's `ga:umbrella`, else that of the nearest theme of its lineage,
//! applies; a website without one keeps the single-bar header. Marks of the
//! website's own, or of a theme before the one with the umbrella, replace the
//! partner marks.
use {
    super::{
        chrome_sources::ChromeSources,
        identity::SiteIdentity,
        umbrella_error::UmbrellaError,
    },
    crate::{header_links::Links, site_base::SiteBases},
    anyhow::Result,
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const TITLE: &str = "http://purl.org/dc/terms/title";

pub(crate) struct Umbrella {
    title:    String,
    identity: SiteIdentity,
    links:    Links,
}

impl Umbrella {
    pub async fn read(
        plan: &Plan,
        sources: &ChromeSources,
        bases: &SiteBases,
    ) -> Result<Option<Self>> {
        let Some(subject) = sources.nearest(plan, "umbrella").await? else {
            return Ok(None);
        };
        let umbrella = Self::single(plan, subject).await?;
        let marks_of = sources
            .nearest_up_to(plan, "identityMark", subject)
            .await?
            .unwrap_or(&umbrella);
        Self::of(plan, &umbrella, marks_of, bases).await.map(Some)
    }

    /// The only umbrella that `subject` selects.
    async fn single(plan: &Plan, subject: &NamedNode) -> Result<NamedNode> {
        let mut rows = plan.source.objects(subject, "umbrella").await?;
        let Some(row) = rows.next().await? else {
            return Err(UmbrellaError::NotIdentified.into());
        };
        if rows.next().await?.is_some() {
            return Err(UmbrellaError::Ambiguous(subject.clone()).into());
        }
        match &row["value"] {
            Term::NamedNode(node) => Ok(node.clone()),
            _ => Err(UmbrellaError::NotIdentified.into()),
        }
    }

    async fn of(
        plan: &Plan,
        umbrella: &NamedNode,
        marks_of: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Self> {
        if !plan.source.has_type(umbrella, "Umbrella").await? {
            return Err(UmbrellaError::Untyped(umbrella.clone()).into());
        }
        let missing = |property| {
            UmbrellaError::Missing { subject: umbrella.clone(), property }
        };
        let title = match plan
            .source
            .optional_by(umbrella, &NamedNode::new(TITLE)?)
            .await?
        {
            Some(Term::Literal(text)) if !text.value().trim().is_empty() => {
                text.value().trim().to_owned()
            },
            _ => return Err(missing("dct:title").into()),
        };
        let identity = SiteIdentity::of(plan, umbrella, marks_of, bases)
            .await?
            .ok_or_else(|| missing("ga:brandLogo"))?;
        let links = Links::of(plan, umbrella, bases).await?;
        Ok(Self { title, identity, links })
    }

    /// The parent strip carries the shared brand, links and partner marks.
    pub fn strip_html(&self, prefix: &str) -> String {
        let title = esc(&self.title);
        let links = self.links.html(prefix);
        let links = if links.is_empty() {
            String::new()
        } else {
            format!(
                "<nav class=\"umbrella-links\" \
                 aria-label=\"{title}\">{links}</nav>"
            )
        };
        format!(
            "<div class=\"umbrella-bar\"><div \
             class=\"header-grid\">{brand}{links}<div \
             class=\"umbrella-marks\">{marks}</div></div></div>",
            brand = self.identity.brand_html(prefix),
            marks = self.identity.marks_html(prefix),
        )
    }

    /// Publish the umbrella's embedded images.
    pub async fn assets(
        &self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        self.identity.assets(stage, files).await
    }
}
