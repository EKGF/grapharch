//! The generated Markdown of the Specs pages: specification cards, edition
//! cards, each in the resource-list card presentation that publication
//! version pages use.
use {
    super::model::{Edition, Specification},
    anyhow::Result,
    grapharch_core::page::slug,
    serde::Serialize,
    std::collections::{BTreeMap, HashMap},
};

#[derive(Serialize)]
struct Frontmatter {
    grapharch: Hints,
}

#[derive(Serialize)]
struct Hints {
    resource_sections: [String; 1],
    // bounded: one entry per card of a capped page.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    card_icons:        BTreeMap<String, CardIcon>,
}

#[derive(Serialize)]
struct CardIcon {
    name:  String,
    tone:  String,
    #[serde(skip_serializing_if = "Option::is_none")]
    badge: Option<String>,
}

/// Heading anchors, numbered on repetition as the renderer numbers them.
#[derive(Default)]
struct Anchors(
    // bounded: one entry per heading of a capped page.
    HashMap<String, usize>,
);

impl Anchors {
    fn next(&mut self, title: &str) -> String {
        let base = slug(title);
        let occurrence = self.0.entry(base.clone()).or_insert(0);
        let anchor = if *occurrence == 0 {
            base
        } else {
            format!("{base}-{occurrence}")
        };
        *occurrence += 1;
        anchor
    }
}

/// One generated Specs page: its route, title and Markdown.
pub(super) struct CardPage {
    pub(super) route: String,
    pub(super) title: String,
    pub(super) body:  String,
    /// Every relative link the page makes to a published edition, which the
    /// website resolves as a retained reference rather than a page.
    // bounded: one per card.
    pub(super) links: Vec<String>,
}

/// A page of cards in preparation.
struct Cards {
    route:   String,
    title:   String,
    anchors: Anchors,
    hints:   Hints,
    body:    String,
    links:   Vec<String>,
}

impl Cards {
    fn new(route: String, title: &str, lead: Option<&str>) -> Self {
        let mut anchors = Anchors::default();
        let hints = Hints {
            resource_sections: [anchors.next(title)],
            card_icons:        BTreeMap::new(),
        };
        let mut body = format!("# {}\n\n", text(title));
        if let Some(lead) = lead {
            body.push_str(&format!("{}\n\n", text(lead)));
        }
        Self {
            route,
            title: title.to_owned(),
            anchors,
            hints,
            body,
            links: Vec::new(),
        }
    }

    /// A card whose title links `href`; `meta` is its small metadata line.
    fn card(
        &mut self,
        title: &str,
        href: String,
        description: Option<&str>,
        icon: Option<(&(String, String), Option<&str>)>,
        meta: &[String],
    ) {
        let anchor = self.anchors.next(title);
        if let Some(((name, tone), badge)) = icon {
            self.hints.card_icons.insert(anchor, CardIcon {
                name:  name.clone(),
                tone:  tone.clone(),
                badge: badge.map(str::to_owned),
            });
        }
        self.body
            .push_str(&format!("### [{}](<{href}>)\n\n", text(title)));
        if let Some(description) = description {
            self.body.push_str(&format!("{}\n\n", text(description)));
        }
        if !meta.is_empty() {
            self.body.push_str(&format!("*{}*\n\n", meta.join(" · ")));
        }
        self.links.push(href);
    }

    fn finish(self) -> Result<CardPage> {
        let frontmatter = grapharch_core::yaml::to_string(&Frontmatter {
            grapharch: self.hints,
        })?;
        Ok(CardPage {
            route: self.route,
            title: self.title,
            body:  format!("---\n{frontmatter}---\n{}", self.body),
            links: self.links,
        })
    }
}

/// The page listing the editions of one specification.
pub(super) fn editions(
    route: String,
    title: &str,
    specification: &Specification,
) -> Result<CardPage> {
    let mut cards =
        Cards::new(route, title, specification.description.as_deref());
    for edition in &specification.editions {
        let href = edition.route.href_from(&cards.route);
        let meta = edition_meta(edition);
        cards.card(
            &edition.title,
            href,
            edition.description.as_deref(),
            edition
                .icon
                .as_ref()
                .map(|icon| (icon, edition.status.as_deref())),
            &meta,
        );
    }
    cards.finish()
}

/// The page listing several specifications, one card each.
pub(super) fn specifications(
    route: String,
    title: &str,
    specifications: &[Specification],
    ontology_family: bool,
) -> Result<CardPage> {
    if ontology_family {
        return Ok(CardPage {
            links: specifications
                .iter()
                .map(|specification| {
                    specification.editions[0].route.href_from(&route)
                })
                .collect(),
            route,
            title: title.to_owned(),
            body: format!("# {}\n", text(title)),
        });
    }
    let mut cards = Cards::new(route, title, None);
    for specification in specifications {
        let href = match specification.editions.as_slice() {
            [only] => only.route.href_from(&cards.route),
            _ => format!("{}/index.md", specification.slug),
        };
        let mut meta = Vec::new();
        if specification.editions.len() > 1 {
            meta.push(format!(
                "{} editions",
                specification.editions.len()
            ));
        }
        if let Some(counts) = specification.counts {
            meta.push(counts.label());
        } else if let Some(subject) = &specification.subject {
            meta.push(format!("[Data page](<{}>)", subject.as_str()));
        }
        cards.card(
            &specification.title,
            href,
            specification.description.as_deref(),
            None,
            &meta,
        );
    }
    let mut page = cards.finish()?;
    // Links to the per-specification edition pages are ordinary page links.
    page.links.retain(|link| !link.ends_with("/index.md"));
    Ok(page)
}

/// The metadata line of an edition card: its status, unless an icon badge
/// shows it.
fn edition_meta(edition: &Edition) -> Vec<String> {
    match (&edition.icon, &edition.status) {
        (None, Some(status)) => vec![text(status)],
        _ => Vec::new(),
    }
}

/// Escape Markdown syntax in plain text.
fn text(value: &str) -> String {
    let mut output = String::new();
    for c in value.chars() {
        if "\\`*_{}[]<>#|!".contains(c) {
            output.push('\\');
        }
        output.push(c);
    }
    output
}
