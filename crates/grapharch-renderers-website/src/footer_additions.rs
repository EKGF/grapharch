//! Columns the profile adds to the generated repository footer: the sibling
//! websites of its `ga:siteRegistry`, under `ga:relatedSitesTitle`, and its own
//! `ga:footerGroup` groups.
use {
    super::{
        catalog::Catalog,
        site_chrome::{ChromeSources, FooterGroup, FooterNotes, SocialLinks},
    },
    anyhow::{Result, bail, ensure},
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::Term,
};

/// The column heading when the profile names none.
const RELATED_SITES: &str = "Related sites";
const MAX_GROUPS: usize = 6;

pub(super) struct FooterAdditions {
    related: String,
    // bounded: at most MAX_GROUPS groups.
    groups:  Vec<FooterGroup>,
    social:  SocialLinks,
    notes:   FooterNotes,
}

impl FooterAdditions {
    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let title = match plan
            .source
            .optional(&plan.profile, "relatedSitesTitle")
            .await?
        {
            None => RELATED_SITES.to_owned(),
            Some(Term::Literal(title)) if !title.value().trim().is_empty() => {
                title.value().to_owned()
            },
            Some(_) => bail!("ga:relatedSitesTitle must be a nonempty literal"),
        };
        let mut links = String::new();
        for (label, url) in catalog
            .siblings
            .siblings()
            .take(super::site_registry::FOOTER_SITES)
        {
            links.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                esc(url.as_str()),
                esc(label)
            ));
        }
        let related = if links.is_empty() {
            String::new()
        } else {
            format!(
                "<nav class=\"repository-related-sites\" \
                 aria-label=\"{title}\"><h2>{title}</h2>{links}</nav>",
                title = esc(&title)
            )
        };
        let bases = &catalog.bases;
        let mut groups = Vec::new();
        let mut rows =
            plan.source.objects(&plan.profile, "footerGroup").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                groups.len() < MAX_GROUPS,
                "profile footer groups exceed {MAX_GROUPS}"
            );
            groups.push(FooterGroup::read(plan, &row["value"], bases).await?);
        }
        groups.sort_by_key(FooterGroup::order);
        for pair in groups.windows(2) {
            ensure!(
                pair[0].order() != pair[1].order(),
                "profile footer groups require distinct orders"
            );
        }
        Ok(Self {
            related,
            groups,
            social: SocialLinks::read(
                plan,
                &ChromeSources::read(plan).await?,
                bases,
            )
            .await?,
            notes: FooterNotes::read(plan, None, bases).await?,
        })
    }

    /// The footer's notes row: social icons, the copyright line and notes,
    /// before the GraphArch credit.
    pub(super) fn notes_html(&self, prefix: &str) -> Result<String> {
        let social = if self.social.is_empty() {
            String::new()
        } else {
            format!(
                "<div class=\"site-footer-social\">{}</div>",
                self.social.html(prefix)
            )
        };
        Ok(format!("{social}{}", self.notes.html(prefix)?))
    }

    /// The profile's notes alone, for a footer without other additions.
    pub(super) fn own_notes_html(&self, prefix: &str) -> Result<String> {
        self.notes.notes_html(prefix)
    }

    /// The added columns, after the generated ones.
    pub(super) fn html(&self, prefix: &str) -> Result<String> {
        let mut html = self.related.clone();
        for group in &self.groups {
            html.push_str(&group.html(prefix, &self.social)?);
        }
        Ok(html)
    }
}
