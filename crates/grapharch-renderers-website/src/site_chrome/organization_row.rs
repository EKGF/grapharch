//! The strip above the header of a website: the umbrella that the project or
//! its theme states, or a default for a repository in a family. The default is
//! the umbrella of the organization, else a slim row with the name of the
//! organization and its families, which open the menu of repository families.
//! A default never ends a build.
use {
    super::{
        chrome_sources::ChromeSources,
        family_menu::FamilyMenu,
        identity::SiteIdentity,
        umbrella::{Brand, Umbrella},
        umbrella_error::UmbrellaError,
    },
    crate::{
        catalog::Catalog,
        header_links::Links,
        site_link::{HEADER_SCHEMES, SiteLink},
        theme::Theme,
    },
    anyhow::Result,
    grapharch_core::site_issue::SiteIssue,
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
    url::Url,
};

const SUBJECT: &str = "http://purl.org/dc/terms/subject";

/// Everything that decides which strip a website has.
pub(crate) struct ParentStrip<'a> {
    pub(crate) plan:        &'a Plan,
    pub(crate) sources:     &'a ChromeSources,
    pub(crate) catalog:     &'a Catalog,
    pub(crate) theme:       Theme,
    pub(crate) theme_iri:   &'a NamedNode,
    pub(crate) identity:    &'a SiteIdentity,
    pub(crate) family_menu: Option<&'a FamilyMenu>,
}

impl ParentStrip<'_> {
    pub(crate) async fn read(&self) -> Result<Option<Umbrella>> {
        let bases = &self.catalog.bases;
        if let Some(subject) =
            self.sources.nearest(self.plan, "umbrella").await?
        {
            let stated =
                Umbrella::stated(self.plan, self.sources, subject, bases)
                    .await?;
            if stated.is_some() && !self.theme.umbrella_strip() {
                return Err(UmbrellaError::UnsupportedSkin(
                    self.theme_iri.clone(),
                )
                .into());
            }
            return Ok(stated);
        }
        // A brand logo of the website's own is above its title already.
        let Some(menu) = self.family_menu.filter(|menu| {
            menu.in_family &&
                self.theme.umbrella_strip() &&
                !self.identity.has_brand()
        }) else {
            return Ok(None);
        };
        self.of_organization(menu).await
    }

    async fn of_organization(
        &self,
        menu: &FamilyMenu,
    ) -> Result<Option<Umbrella>> {
        let (plan, bases) = (self.plan, &self.catalog.bases);
        let address = plan.source.text(&menu.iri, "url").await?;
        // The website of the organization itself needs no row that leads to
        // it.
        if bases.locate(&Url::parse(&address)?).is_some() {
            return Ok(None);
        }
        match self.stated_by_organization(menu).await {
            Ok(Some(stated)) => return Ok(stated),
            Ok(None) => {},
            Err(error) => {
                let root = match plan
                    .source
                    .optional(&menu.iri, "familiesRepository")
                    .await?
                {
                    Some(Term::NamedNode(root)) => Some(root),
                    _ => None,
                };
                self.catalog.issues.report(
                    SiteIssue::UnusableOrganizationUmbrella {
                        organization: menu.owner.clone(),
                        root,
                        reason: format!("{error:#}"),
                    }
                    .diagnostic(&plan.target),
                )?;
            },
        }
        Ok(Some(Umbrella {
            title: menu.owner.clone(),
            brand: Brand::Name(SiteLink::authored(
                &address,
                HEADER_SCHEMES,
                "organization",
                bases,
            )?),
            links: Links::to_anchors(&menu.families),
        }))
    }

    /// The umbrella that the families file of the organization states, else
    /// one that GraphArch has for it. `None` without either, and `Some(None)`
    /// when the organization wants no row.
    async fn stated_by_organization(
        &self,
        menu: &FamilyMenu,
    ) -> Result<Option<Option<Umbrella>>> {
        let plan = self.plan;
        let account = plan
            .source
            .optional_by(&menu.iri, &NamedNode::new(SUBJECT)?)
            .await?;
        let account = match account {
            Some(Term::NamedNode(account)) => Some(account),
            _ => None,
        };
        for subject in std::iter::once(&menu.iri).chain(&account) {
            let mut stated = plan.source.objects(subject, "umbrella").await?;
            if stated.next().await?.is_none() {
                continue;
            }
            let Some(umbrella) = Umbrella::single(plan, subject).await? else {
                return Ok(Some(None));
            };
            // Marks of the website's own replace those of the umbrella.
            let marks_of = self
                .sources
                .nearest(plan, "identityMark")
                .await?
                .unwrap_or(&umbrella);
            return Umbrella::of(plan, &umbrella, marks_of, &self.catalog.bases)
                .await
                .map(|umbrella| Some(Some(umbrella)));
        }
        Ok(None)
    }
}
