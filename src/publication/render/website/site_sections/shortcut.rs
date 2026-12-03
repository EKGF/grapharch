//! Sections whose tab opens a published file directly, such as the Specs tab
//! of a website with one specification edition (`ga:SectionShortcut`).
use {
    crate::publication::{render::model::Plan, site_section::SectionIri, term},
    anyhow::{Result, bail, ensure},
    oxrdf::Term,
    std::collections::BTreeMap,
};

/// The website-relative route each shortcut section's tab opens.
#[derive(Default)]
pub(super) struct Shortcuts(
    // bounded: at most one per declared section.
    BTreeMap<SectionIri, String>,
);

impl Shortcuts {
    pub(super) async fn read(plan: &Plan) -> Result<Self> {
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?section ?route WHERE {{ {} }} ORDER BY ?section",
                plan.source.pattern(
                    &format!(
                        "?shortcut a {} ; {} ?section ; {} ?route",
                        term("SectionShortcut"),
                        term("siteSection"),
                        term("editionRoute")
                    ),
                    0
                )
            ))
            .await?;
        let mut shortcuts = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(section), Term::Literal(route)) =
                (&row["section"], &row["route"])
            else {
                bail!(
                    "a section shortcut names a section IRI and a route \
                     literal"
                )
            };
            let route =
                crate::publication::document::specs::EditionRoute::try_new(
                    route.value(),
                )?;
            ensure!(
                shortcuts
                    .insert(
                        SectionIri::new(section.clone()),
                        route.as_str().to_owned()
                    )
                    .is_none(),
                "website section {section} has more than one shortcut"
            );
        }
        Ok(Self(shortcuts))
    }

    pub(super) fn route(&self, section: &SectionIri) -> Option<&str> {
        self.0.get(section).map(String::as_str)
    }

    pub(super) fn sections(&self) -> impl Iterator<Item = &SectionIri> {
        self.0.keys()
    }
}
