//! An authored website footer: ordered groups of text or links, then ordered
//! notes. A profile's footer replaces that of its theme lineage.
use {
    super::{
        super::site_base::SiteBases,
        footer_group::{
            FooterGroup,
            GroupBody,
            description,
            distinct,
            identified,
        },
        footer_link::order,
        footer_markdown::FooterText,
        social::SocialLinks,
    },
    crate::publication::render::{markup::html_escape as esc, model::Plan},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const RIGHTS: &str = "http://purl.org/dc/terms/rights";
const MAX_GROUPS: usize = 6;
const MAX_NOTES: usize = 4;

pub(in crate::publication::render::website) struct SiteFooter {
    // bounded: at most MAX_GROUPS groups and MAX_NOTES notes.
    groups:  Vec<FooterGroup>,
    notes:   Vec<(u32, FooterText)>,
    social:  SocialLinks,
    license: Option<super::footer_license::FooterLicense>,
    /// The profile's copyright statement (`dct:rights`).
    rights:  Option<String>,
}

impl SiteFooter {
    pub async fn read(
        plan: &Plan,
        sources: &super::ChromeSources,
    ) -> Result<Option<Self>> {
        let Some(subject) = sources.nearest(plan, "siteFooter").await? else {
            return Ok(None);
        };
        let footer = match plan.source.optional(subject, "siteFooter").await? {
            None => return Ok(None),
            Some(Term::NamedNode(footer)) => footer,
            Some(_) => bail!("ga:siteFooter must be a footer IRI"),
        };
        ensure!(
            plan.source.has_type(&footer, "SiteFooter").await?,
            "{footer} is not a declared ga:SiteFooter"
        );
        let bases = SiteBases::read(plan).await?;
        let mut groups = Vec::new();
        let mut rows = plan.source.objects(&footer, "footerGroup").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                groups.len() < MAX_GROUPS,
                "footer exceeds {MAX_GROUPS} groups"
            );
            groups.push(FooterGroup::read(plan, &row["value"], &bases).await?);
        }
        ensure!(
            !groups.is_empty(),
            "{footer} requires a ga:footerGroup"
        );
        let mut notes = Vec::new();
        let mut rows = plan.source.objects(&footer, "footerNote").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                notes.len() < MAX_NOTES,
                "footer exceeds {MAX_NOTES} notes"
            );
            let note = identified(&row["value"], "footer note")?;
            notes.push((
                order(plan, &note, "footer note").await?,
                FooterText::try_new(
                    description(plan, &note).await?.ok_or_else(|| {
                        anyhow::anyhow!(
                            "footer note {note} requires dct:description"
                        )
                    })?,
                    &bases,
                )?,
            ));
        }
        groups.sort_by_key(|group| group.order);
        notes.sort_by_key(|(order, _)| *order);
        distinct(
            groups.iter().map(|group| group.order),
            "footer groups",
        )?;
        distinct(
            notes.iter().map(|(order, _)| *order),
            "footer notes",
        )?;
        let social = SocialLinks::read(plan, &bases).await?;
        if social.is_empty() {
            groups.retain(|group| !matches!(group.body, GroupBody::Social));
        }
        let license =
            super::footer_license::FooterLicense::read(plan, &footer, &bases)
                .await?;
        let rights = match plan
            .source
            .optional_by(&plan.profile, &NamedNode::new_unchecked(RIGHTS))
            .await?
        {
            None => None,
            Some(Term::Literal(text)) => Some(text.value().to_owned()),
            Some(_) => bail!("profile dct:rights must be a literal"),
        };
        Ok(Some(Self {
            groups,
            notes,
            social,
            license,
            rights,
        }))
    }

    /// The footer, closed by the engine's generator credit and provenance
    /// unless the profile omits them.
    pub fn html(&self, prefix: &str, credit: bool) -> Result<String> {
        let mut html = String::from(
            "<footer class=\"site-footer\"><div \
             class=\"site-footer-inner\"><div class=\"site-footer-grid\">",
        );
        for group in &self.groups {
            html.push_str(&group.html(prefix, &self.social)?);
        }
        html.push_str("</div><div class=\"site-footer-notes\">");
        if let Some(license) = &self.license {
            html.push_str(&license.html(prefix));
        }
        if let Some(rights) = &self.rights {
            html.push_str(&format!(
                "<p class=\"site-footer-rights\">{}</p>",
                esc(rights)
            ));
        }
        for (_, note) in &self.notes {
            html.push_str(&format!("<p>{}</p>", note.html(prefix)?));
        }
        if credit {
            html.push_str(&format!(
                "<p class=\"site-footer-credit\">{} · <a \
                 href=\"{prefix}provenance.html\">Provenance</a></p>",
                super::super::super::credit::html()
            ));
        }
        html.push_str("</div></div></footer>");
        Ok(html)
    }
}
