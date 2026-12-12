//! An authored website footer: ordered groups of text, links or social
//! icons, then the licence badge, copyright line and ordered notes, in the
//! shared footer frame. A profile's footer replaces that of its theme lineage.
use {
    super::{
        super::site_base::SiteBases,
        footer_group::{FooterGroup, GroupBody, distinct},
        footer_notes::FooterNotes,
        social::SocialLinks,
    },
    crate::publication::renderers::engine::model::Plan,
    anyhow::{Result, bail, ensure},
    oxrdf::Term,
};

const MAX_GROUPS: usize = 6;

pub(in crate::publication::renderers::engine::website) struct SiteFooter {
    // bounded: at most MAX_GROUPS groups.
    groups:  Vec<FooterGroup>,
    notes:   FooterNotes,
    social:  SocialLinks,
    license: Option<super::footer_license::FooterLicense>,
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
        groups.sort_by_key(|group| group.order);
        distinct(
            groups.iter().map(|group| group.order),
            "footer groups",
        )?;
        let social = SocialLinks::read(plan, sources, &bases).await?;
        if social.is_empty() {
            groups.retain(|group| !matches!(group.body, GroupBody::Social));
        }
        let license =
            super::footer_license::FooterLicense::read(plan, &footer, &bases)
                .await?;
        let notes = FooterNotes::read(plan, &footer, &bases).await?;
        Ok(Some(Self { groups, notes, social, license }))
    }

    /// The footer in the shared frame, closed by the GraphArch credit.
    pub fn html(&self, prefix: &str) -> Result<String> {
        let mut columns = String::new();
        for group in &self.groups {
            columns.push_str(&group.html(prefix, &self.social)?);
        }
        let mut notes = String::new();
        if let Some(license) = &self.license {
            notes.push_str(&license.html(prefix));
        }
        notes.push_str(&self.notes.html(prefix)?);
        Ok(super::FooterFrame {
            variant: None,
            columns: &columns,
            notes:   &notes,
        }
        .html(prefix))
    }
}
