//! One titled footer group: Markdown text, ordered links or social icons.
use {
    super::{
        super::site_base::SiteBases,
        footer_link::{FooterLink, order, title},
        footer_markdown::FooterText,
        social::SocialLinks,
    },
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const DESCRIPTION: &str = "http://purl.org/dc/terms/description";
const MAX_LINKS: usize = 16;

pub(in crate::publication::renderers::engine::website) struct FooterGroup {
    pub(super) order: u32,
    title:            String,
    pub(super) body:  GroupBody,
}

pub(super) enum GroupBody {
    Text(FooterText),
    // bounded: at most MAX_LINKS links.
    Links(Vec<FooterLink>),
    /// The profile's social links, as icons.
    Social,
}

impl FooterGroup {
    pub(in crate::publication::renderers::engine::website) fn order(
        &self,
    ) -> u32 {
        self.order
    }

    pub(in crate::publication::renderers::engine::website) async fn read(
        plan: &Plan,
        value: &Term,
        bases: &SiteBases,
    ) -> Result<Self> {
        let group = identified(value, "footer group")?;
        let mut links = Vec::new();
        let mut rows = plan.source.objects(&group, "footerLink").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                links.len() < MAX_LINKS,
                "footer group exceeds {MAX_LINKS} links"
            );
            links.push(FooterLink::read(plan, &row["value"], bases).await?);
        }
        let social = super::flag::Flag::new("socialLinks", false)
            .read(plan, &group)
            .await?;
        let body = match (description(plan, &group).await?, links.is_empty()) {
            (None, true) if social => GroupBody::Social,
            (Some(text), true) if !social => {
                GroupBody::Text(FooterText::try_new(text, bases)?)
            },
            (None, false) if !social => {
                links.sort_by_key(FooterLink::order);
                distinct(
                    links.iter().map(FooterLink::order),
                    "footer links",
                )?;
                GroupBody::Links(links)
            },
            _ => {
                bail!(
                    "footer group {group} requires exactly one of \
                     dct:description, ga:footerLink or ga:socialLinks"
                )
            },
        };
        Ok(Self {
            order: order(plan, &group, "footer group").await?,
            title: title(plan, &group).await?,
            body,
        })
    }

    pub(in crate::publication::renderers::engine::website) fn html(
        &self,
        prefix: &str,
        social: &SocialLinks,
    ) -> Result<String> {
        let title = esc(&self.title);
        Ok(match &self.body {
            GroupBody::Text(text) => {
                format!(
                    "<section class=\"site-footer-group\"><h2>{title}</\
                     h2><p>{}</p></section>",
                    text.html(prefix)?
                )
            },
            GroupBody::Social => {
                format!(
                    "<nav class=\"site-footer-group\" \
                     aria-label=\"{title}\"><h2>{title}</h2><div \
                     class=\"site-footer-social\">{}</div></nav>",
                    social.html(prefix)
                )
            },
            GroupBody::Links(links) => {
                format!(
                    "<nav class=\"site-footer-group\" \
                     aria-label=\"{title}\"><h2>{title}</h2><ul>{}</ul></nav>",
                    links
                        .iter()
                        .map(|link| link.html(prefix))
                        .collect::<String>()
                )
            },
        })
    }
}

pub(super) fn identified(value: &Term, kind: &str) -> Result<NamedNode> {
    match value {
        Term::NamedNode(node) => Ok(node.clone()),
        _ => bail!("{kind} must be an identified resource"),
    }
}

pub(super) async fn description(
    plan: &Plan,
    subject: &NamedNode,
) -> Result<Option<String>> {
    match plan
        .source
        .optional_by(subject, &NamedNode::new_unchecked(DESCRIPTION))
        .await?
    {
        None => Ok(None),
        Some(Term::Literal(text)) => Ok(Some(text.value().to_owned())),
        Some(_) => bail!("{subject} dct:description must be a literal"),
    }
}

pub(super) fn distinct(
    orders: impl Iterator<Item = u32>,
    kind: &str,
) -> Result<()> {
    let mut previous = None;
    for order in orders {
        ensure!(
            previous != Some(order),
            "{kind} require distinct orders"
        );
        previous = Some(order);
    }
    Ok(())
}
