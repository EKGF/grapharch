//! The explicit layout of one heading-identified section: its card columns,
//! list markers, card arrangement, card action style and surface.
use {
    crate::publication::render::model::Plan,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// How a section arranges its level-three headings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::publication::render::website) enum Arrangement {
    /// Cards in a grid.
    #[default]
    Grid,
    /// The first card spans two columns and every row beside the others.
    Lead,
    /// Level-three headings stay headings of continuous prose.
    Prose,
}

/// The layout a page declares for one section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::publication::render::website) struct SectionStyle {
    columns:      Option<u8>,
    lists:        Option<&'static str>,
    arrangement:  Arrangement,
    card_actions: Option<&'static str>,
    surface:      Option<&'static str>,
    intro:        Option<&'static str>,
    marked_links: bool,
}

impl SectionStyle {
    /// Every section style of `page`, by heading anchor.
    pub async fn read_all(
        plan: &Plan,
        page: &NamedNode,
    ) -> Result<BTreeMap<String, Self>> {
        // bounded: at most 128 section styles per page.
        let mut styles = BTreeMap::new();
        let mut rows = plan.source.objects(page, "sectionStyle").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                styles.len() < 128,
                "page exceeds 128 section styles"
            );
            let Term::NamedNode(binding) = &row["value"] else {
                bail!("section style must be an identified resource")
            };
            let anchor = plan.source.text(binding, "headingAnchor").await?;
            let style = Self::read(plan, binding).await?;
            ensure!(
                styles.insert(anchor.clone(), style).is_none(),
                "duplicate section style {anchor}"
            );
        }
        Ok(styles)
    }

    async fn read(plan: &Plan, binding: &NamedNode) -> Result<Self> {
        let text = async |property: &str| -> Result<Option<String>> {
            match plan.source.optional(binding, property).await? {
                None => Ok(None),
                Some(Term::Literal(value)) => {
                    Ok(Some(value.value().to_owned()))
                },
                Some(_) => bail!("section style {property} must be a literal"),
            }
        };
        let columns = match text("columnCount").await? {
            None => None,
            Some(value) => {
                let columns =
                    value.parse::<u8>().ok().filter(|n| (1..=4).contains(n));
                Some(columns.ok_or_else(|| {
                    anyhow::anyhow!("section columns must be 1–4, not {value}")
                })?)
            },
        };
        let lists = match text("listMarker").await?.as_deref() {
            None => None,
            Some("plain") => Some("plain"),
            Some("disc") => Some("disc"),
            Some(other) => bail!("unsupported section list marker {other}"),
        };
        let arrangement = match text("cardArrangement").await?.as_deref() {
            None | Some("grid") => Arrangement::Grid,
            Some("lead") => Arrangement::Lead,
            Some("prose") => Arrangement::Prose,
            Some(other) => bail!("unsupported section arrangement {other}"),
        };
        let card_actions = match text("cardActionStyle").await?.as_deref() {
            None => None,
            Some("buttons") => Some("buttons"),
            Some("block") => Some("block"),
            Some("links") => Some("links"),
            Some(other) => bail!("unsupported card action style {other}"),
        };
        let surface = match text("sectionSurface").await?.as_deref() {
            None => None,
            Some("muted") => Some("muted"),
            Some("accent") => Some("accent"),
            Some(other) => bail!("unsupported section surface {other}"),
        };
        let intro = match text("introductionMeasure").await?.as_deref() {
            None => None,
            Some("narrow") => Some("narrow"),
            Some("centered") => Some("centered"),
            Some(other) => bail!("unsupported introduction measure {other}"),
        };
        let marked_links = match text("cardLinkMarker").await?.as_deref() {
            None => false,
            Some("marked") => true,
            Some(other) => bail!("unsupported card link marker {other}"),
        };
        Ok(Self {
            columns,
            lists,
            arrangement,
            card_actions,
            surface,
            intro,
            marked_links,
        })
    }

    /// How the section arranges its level-three headings.
    pub fn arrangement(&self) -> Arrangement { self.arrangement }

    /// Whether linked cards end with their link's icon.
    pub fn marked_links(&self) -> bool { self.marked_links }

    /// The section classes this style adds.
    pub fn classes(&self) -> String {
        let mut classes = String::new();
        if let Some(columns) = self.columns {
            classes.push_str(&format!(" project-columns-{columns}"));
        }
        if let Some(lists) = self.lists {
            classes.push_str(&format!(" project-lists-{lists}"));
        }
        classes.push_str(match self.arrangement {
            Arrangement::Grid => "",
            Arrangement::Lead => " project-section-lead",
            Arrangement::Prose => " project-section-prose",
        });
        if let Some(actions) = self.card_actions {
            classes.push_str(&format!(" project-card-{actions}"));
        }
        if let Some(surface) = self.surface {
            classes.push_str(&format!(" project-surface-{surface}"));
        }
        if let Some(intro) = self.intro {
            classes.push_str(&format!(" project-intro-{intro}"));
        }
        classes
    }
}
