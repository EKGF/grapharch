//! The parent site that a website belongs to (`ga:Umbrella`): its identity,
//! links and partner marks, in a strip above the site's own bar. The
//! profile's `ga:umbrella`, else that of the nearest theme of its lineage,
//! applies, and `ga:umbrella ()` says that there is none. Without either the
//! organization of the website can have a row (see `organization_row`). Marks
//! of the website's own, or of a theme before the one with the umbrella,
//! replace the partner marks.
use {
    super::{
        chrome_sources::ChromeSources,
        identity::{NIL, SiteIdentity},
        umbrella_error::UmbrellaError,
    },
    crate::{header_links::Links, site_base::SiteBases, site_link::SiteLink},
    anyhow::Result,
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const TITLE: &str = "http://purl.org/dc/terms/title";

pub(crate) struct Umbrella {
    pub(super) title: String,
    pub(super) brand: Brand,
    pub(super) links: Links,
}

/// What a strip shows of the parent.
pub(super) enum Brand {
    /// The logo, with the partner marks.
    Marks(SiteIdentity),
    /// The name of an organization that states no umbrella.
    Name(SiteLink),
}

impl Umbrella {
    /// The umbrella that `subject`, the profile or a theme, states.
    pub(super) async fn stated(
        plan: &Plan,
        sources: &ChromeSources,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Option<Self>> {
        let Some(umbrella) = Self::single(plan, subject).await? else {
            return Ok(None);
        };
        let marks_of = sources
            .nearest_up_to(plan, "identityMark", subject)
            .await?
            .unwrap_or(&umbrella);
        Self::of(plan, &umbrella, marks_of, bases).await.map(Some)
    }

    /// The only umbrella that `subject` selects, or `None` for an empty list.
    pub(super) async fn single(
        plan: &Plan,
        subject: &NamedNode,
    ) -> Result<Option<NamedNode>> {
        let mut rows = plan.source.objects(subject, "umbrella").await?;
        let Some(row) = rows.next().await? else {
            return Err(UmbrellaError::NotIdentified.into());
        };
        if rows.next().await?.is_some() {
            return Err(UmbrellaError::Ambiguous(subject.clone()).into());
        }
        match &row["value"] {
            Term::NamedNode(node) if node.as_str() == NIL => Ok(None),
            Term::NamedNode(node) => Ok(Some(node.clone())),
            _ => Err(UmbrellaError::NotIdentified.into()),
        }
    }

    pub(super) async fn of(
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
        Ok(Self { title, brand: Brand::Marks(identity), links })
    }

    /// Whether the strip has a logo and partner marks.
    pub fn has_marks(&self) -> bool { matches!(self.brand, Brand::Marks(_)) }

    /// The parent strip carries the shared brand, links and partner marks.
    /// `with_menu` adds to the brand what belongs beside it.
    pub fn strip_html(
        &self,
        prefix: &str,
        with_menu: impl Fn(&str) -> String,
    ) -> String {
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
        let (brand, marks) = match &self.brand {
            Brand::Marks(identity) => {
                (
                    identity.brand_html(prefix),
                    identity.marks_html(prefix),
                )
            },
            Brand::Name(link) => {
                let name = format!(
                    "<a class=\"umbrella-name\" href=\"{}\">{title}</a>",
                    esc(&link.href(prefix))
                );
                (name, String::new())
            },
        };
        let brand = with_menu(&brand);
        format!(
            "<div class=\"umbrella-bar\"><div \
             class=\"header-grid\">{brand}{links}<div \
             class=\"umbrella-marks\">{marks}</div></div></div>"
        )
    }

    /// Publish the umbrella's embedded images.
    pub async fn assets(
        &self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        match &self.brand {
            Brand::Marks(identity) => identity.assets(stage, files).await,
            Brand::Name(_) => Ok(()),
        }
    }
}
