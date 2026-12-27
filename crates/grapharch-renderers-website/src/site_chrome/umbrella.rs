//! A project family a website belongs to (`ga:Umbrella`): the parent's own
//! identity, links and partner marks, and the member projects offered by the
//! header's project switcher. The profile's `ga:umbrella`, else that of the
//! nearest theme of its lineage, applies; a website without one keeps the
//! single-bar header. A `ga:umbrellaSource` there instead names a hub's
//! published umbrella document, which collection fetched and resolved.
use {
    super::{
        chrome_sources::ChromeSources,
        identity::SiteIdentity,
        umbrella_error::UmbrellaError,
        umbrella_member::UmbrellaMember,
    },
    crate::{
        header_links::Links,
        site_base::SiteBases,
        site_registry::RepositoryUrl,
    },
    anyhow::{Result, bail},
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

/// The most members a project switcher lists.
pub(super) const MAX_MEMBERS: usize = 24;

const TITLE: &str = "http://purl.org/dc/terms/title";

pub(crate) struct Umbrella {
    title:    String,
    identity: SiteIdentity,
    links:    Links,
    // bounded: at most MAX_MEMBERS members.
    members:  Vec<UmbrellaMember>,
    /// The index of the member that is the publishing project.
    current:  Option<usize>,
}

impl Umbrella {
    pub async fn read(
        plan: &Plan,
        sources: &ChromeSources,
        bases: &SiteBases,
    ) -> Result<Option<Self>> {
        let Some(subject) = sources
            .nearest_of(plan, &["umbrella", "umbrellaSource"])
            .await?
        else {
            return Ok(None);
        };
        let direct = Self::single(plan, subject, "umbrella").await?;
        let umbrella = match (
            direct,
            Self::single(plan, subject, "umbrellaSource").await?,
        ) {
            (Some(_), Some(_)) => {
                return Err(UmbrellaError::SelectedTwice(subject.clone()).into());
            },
            (Some(umbrella), None) => umbrella,
            (None, Some(reference)) => {
                // The umbrella source collector names the umbrella it read.
                match Self::single(plan, &reference, "umbrella").await? {
                    Some(umbrella) => umbrella,
                    // Reported when its document could not be read.
                    None if plan
                        .source
                        .has_type(&reference, "UnavailableUmbrellaSource")
                        .await? =>
                    {
                        return Ok(None);
                    },
                    None => {
                        return Err(UmbrellaError::SourceNotCollected(
                            reference,
                        )
                        .into());
                    },
                }
            },
            (None, None) => unreachable!("the subject declares one of both"),
        };
        Self::of(plan, &umbrella, bases).await.map(Some)
    }

    /// The subject's only IRI value of `property`, if it declares one.
    async fn single(
        plan: &Plan,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<NamedNode>> {
        let mut rows = plan.source.objects(subject, property).await?;
        let Some(row) = rows.next().await? else {
            return Ok(None);
        };
        if rows.next().await?.is_some() {
            return Err(UmbrellaError::Ambiguous(subject.clone()).into());
        }
        match &row["value"] {
            Term::NamedNode(node) => Ok(Some(node.clone())),
            _ => Err(UmbrellaError::NotIdentified.into()),
        }
    }

    async fn of(
        plan: &Plan,
        umbrella: &NamedNode,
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
        let identity = SiteIdentity::of(plan, umbrella, bases)
            .await?
            .ok_or_else(|| missing("ga:brandLogo"))?;
        let links = Links::of(plan, umbrella, bases).await?;
        let members = Self::members(plan, umbrella, bases).await?;
        let repository =
            match plan.source.optional(&plan.project, "repository").await? {
                None => None,
                Some(Term::NamedNode(repository)) => {
                    Some(RepositoryUrl::try_new(repository.as_str())?)
                },
                Some(_) => bail!("project ga:repository must be an IRI"),
            };
        let mut current = None;
        for (index, member) in members.iter().enumerate() {
            if member.is(repository.as_ref()) {
                if current.is_some() {
                    return Err(UmbrellaError::AmbiguousCurrent(
                        umbrella.clone(),
                    )
                    .into());
                }
                current = Some(index);
            }
        }
        Ok(Self { title, identity, links, members, current })
    }

    async fn members(
        plan: &Plan,
        umbrella: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Vec<UmbrellaMember>> {
        // bounded: at most MAX_MEMBERS members.
        let mut members = Vec::new();
        let mut rows = plan.source.objects(umbrella, "umbrellaMember").await?;
        while let Some(row) = rows.next().await? {
            if members.len() == MAX_MEMBERS {
                return Err(
                    UmbrellaError::TooManyMembers(umbrella.clone()).into()
                );
            }
            members
                .push(UmbrellaMember::read(plan, &row["value"], bases).await?);
        }
        if members.is_empty() {
            return Err(UmbrellaError::NoMembers(umbrella.clone()).into());
        }
        members.sort_by_key(UmbrellaMember::order);
        if members
            .windows(2)
            .any(|pair| pair[0].order() == pair[1].order())
        {
            return Err(UmbrellaError::DuplicateOrder(umbrella.clone()).into());
        }
        Ok(members)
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

    /// The lower row pairs a project home link with the umbrella switcher.
    pub fn switcher_html(&self, title: &str, prefix: &str) -> String {
        let members = self
            .members
            .iter()
            .enumerate()
            .map(|(index, member)| {
                member.html(prefix, self.current == Some(index))
            })
            .collect::<String>();
        format!(
            "<div class=\"umbrella-site-brand\"><a class=\"site-title\" \
             href=\"{home}\">{title}</a><details \
             class=\"umbrella-projects\"><summary aria-label=\"Switch \
             project\"></summary><ul aria-label=\"{umbrella} \
             projects\">{members}</ul></details></div>",
            title = esc(title),
            home = esc(if prefix.is_empty() { "./" } else { prefix }),
            umbrella = esc(&self.title),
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
