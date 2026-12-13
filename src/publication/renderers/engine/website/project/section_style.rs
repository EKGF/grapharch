//! The explicit layout of one heading-identified section: its card columns,
//! list markers, card arrangement, card action style, surface, heading
//! display, prose style, width and card frame.
use {
    crate::publication::renderers::engine::model::Plan,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// How a section arranges its level-three headings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::publication::renderers::engine::website) enum Arrangement {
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
pub(in crate::publication::renderers::engine::website) struct SectionStyle {
    columns:      Option<u8>,
    lists:        Option<&'static str>,
    arrangement:  Arrangement,
    card_actions: Option<&'static str>,
    surface:      Option<&'static str>,
    intro:        Option<&'static str>,
    marked_links: bool,
    heading:      Option<&'static str>,
    prose:        Option<&'static str>,
    width:        Option<&'static str>,
    cards:        Option<&'static str>,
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
        let pick = async |property: &str,
                          name: &str,
                          allowed: &[&'static str]|
               -> Result<Option<&'static str>> {
            match text(property).await? {
                None => Ok(None),
                Some(value) => {
                    allowed
                        .iter()
                        .find(|candidate| **candidate == value)
                        .copied()
                        .map(Some)
                        .ok_or_else(|| {
                            anyhow::anyhow!(
                                "unsupported section {name} {value}"
                            )
                        })
                },
            }
        };
        let lists = pick("listMarker", "list marker", &[
            "plain", "disc", "terms",
        ])
        .await?;
        let arrangement = match pick("cardArrangement", "arrangement", &[
            "grid", "lead", "prose",
        ])
        .await?
        {
            None | Some("grid") => Arrangement::Grid,
            Some("lead") => Arrangement::Lead,
            Some(_) => Arrangement::Prose,
        };
        let card_actions = pick("cardActionStyle", "card action style", &[
            "buttons", "block", "links",
        ])
        .await?;
        let surface = pick("sectionSurface", "surface", &[
            "muted", "accent", "rule",
        ])
        .await?;
        let intro = pick("introductionMeasure", "introduction measure", &[
            "narrow", "centered",
        ])
        .await?;
        let marked_links =
            pick("cardLinkMarker", "card link marker", &["marked"])
                .await?
                .is_some();
        let heading = pick("headingDisplay", "heading display", &[
            "hidden", "centered",
        ])
        .await?;
        let prose = pick("proseStyle", "prose style", &["caption"]).await?;
        let width = pick("sectionWidth", "width", &["half"]).await?;
        let cards = pick("cardFrame", "card frame", &["plain"]).await?;
        Ok(Self {
            columns,
            lists,
            arrangement,
            card_actions,
            surface,
            intro,
            marked_links,
            heading,
            prose,
            width,
            cards,
        })
    }

    /// How the section arranges its level-three headings.
    pub fn arrangement(&self) -> Arrangement { self.arrangement }

    /// The page introduction class this style selects on the title's anchor.
    pub fn introduction(&self) -> Option<String> {
        self.intro.map(|intro| format!(" project-intro-{intro}"))
    }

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
        for (prefix, value) in [
            ("intro", self.intro),
            ("heading", self.heading),
            ("prose", self.prose),
            ("width", self.width),
            ("cards", self.cards),
        ] {
            if let Some(value) = value {
                classes.push_str(&format!(" project-{prefix}-{value}"));
            }
        }
        classes
    }
}
