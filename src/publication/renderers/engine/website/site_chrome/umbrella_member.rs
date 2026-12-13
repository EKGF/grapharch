//! One project of a `ga:Umbrella`: its title, home URL, short description,
//! order in the project switcher and, optionally, its source repository,
//! which identifies the member a publishing project is.
use {
    super::umbrella_error::UmbrellaError,
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
        website::{
            site_base::SiteBases,
            site_link::{HEADER_SCHEMES, SiteLink},
            site_registry::RepositoryUrl,
        },
    },
    anyhow::Result,
    oxrdf::{NamedNode, Term},
};

const TITLE: &str = "http://purl.org/dc/terms/title";
const DESCRIPTION: &str = "http://purl.org/dc/terms/description";

pub(super) struct UmbrellaMember {
    title:       String,
    description: String,
    url:         SiteLink,
    order:       u32,
    repository:  Option<RepositoryUrl>,
}

impl UmbrellaMember {
    pub async fn read(
        plan: &Plan,
        value: &Term,
        bases: &SiteBases,
    ) -> Result<Self> {
        let Term::NamedNode(member) = value else {
            return Err(UmbrellaError::NotIdentified.into());
        };
        let title = Self::text(plan, member, TITLE, "dct:title").await?;
        let description =
            Self::text(plan, member, DESCRIPTION, "dct:description").await?;
        let url =
            plan.source.optional(member, "url").await?.ok_or_else(|| {
                UmbrellaError::Missing {
                    subject:  member.clone(),
                    property: "ga:url",
                }
            })?;
        let Term::Literal(url) = url else {
            return Err(UmbrellaError::Missing {
                subject:  member.clone(),
                property: "ga:url",
            }
            .into());
        };
        let url = SiteLink::authored(
            url.value(),
            HEADER_SCHEMES,
            "umbrella member",
            bases,
        )?;
        let order =
            crate::publication::core::validation::unsigned(
                &plan.source.optional(member, "order").await?.ok_or_else(
                    || {
                        UmbrellaError::Missing {
                            subject:  member.clone(),
                            property: "ga:order",
                        }
                    },
                )?,
                "umbrella member order",
            )?;
        let repository =
            match plan.source.optional(member, "repository").await? {
                None => None,
                Some(Term::NamedNode(repository)) => {
                    Some(RepositoryUrl::try_new(repository.as_str())?)
                },
                Some(_) => {
                    return Err(UmbrellaError::Missing {
                        subject:  member.clone(),
                        property: "ga:repository as an IRI",
                    }
                    .into());
                },
            };
        Ok(Self { title, description, url, order, repository })
    }

    async fn text(
        plan: &Plan,
        member: &NamedNode,
        predicate: &str,
        property: &'static str,
    ) -> Result<String> {
        match plan
            .source
            .optional_by(member, &NamedNode::new(predicate)?)
            .await?
        {
            Some(Term::Literal(text)) if !text.value().trim().is_empty() => {
                Ok(text.value().trim().to_owned())
            },
            _ => {
                Err(UmbrellaError::Missing {
                    subject: member.clone(),
                    property,
                }
                .into())
            },
        }
    }

    pub fn order(&self) -> u32 { self.order }

    /// Whether this member is the project whose repository is `repository`.
    pub fn is(&self, repository: Option<&RepositoryUrl>) -> bool {
        repository.is_some() && self.repository.as_ref() == repository
    }

    /// The member's entry in the project switcher.
    pub fn html(&self, prefix: &str, current: bool) -> String {
        format!(
            "<li><a href=\"{}\"{}><span \
             class=\"umbrella-project-title\">{}</span><span \
             class=\"umbrella-project-description\">{}</span></a></li>",
            esc(&self.url.href(prefix)),
            if current {
                " aria-current=\"true\""
            } else {
                ""
            },
            esc(&self.title),
            esc(&self.description)
        )
    }
}
