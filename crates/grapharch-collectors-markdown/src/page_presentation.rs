//! Project-page presentation hints from Markdown frontmatter, retained as RDF.
//!
//! Each hint names a heading anchor or an authored label and selects a
//! presentation the website renderer offers. Nothing here inspects the page
//! body; the renderer validates that each named anchor exists.
use {
    anyhow::{Result, ensure},
    grapharch_collector_support::source::FileInput,
    oxrdf::{Literal, NamedNode, Quad},
    serde::Deserialize,
    std::collections::{BTreeMap, BTreeSet},
};

/// Sections of one kind a page may select.
const SECTIONS: usize = 32;
/// Card presentations or timeline statuses per page.
const BINDINGS: usize = 128;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hints {
    pub subject:           Option<String>,
    /// What the home page states about the website, which a build reads
    /// before the page, with [`super::page_head::PageHead`].
    #[serde(default, rename = "site")]
    _site:                 serde::de::IgnoredAny,
    pub hero:              Option<String>,
    /// The hero's background image, an absolute URL subject to the remote
    /// image allowlist.
    pub hero_image:        Option<String>,
    pub fragment:          Option<String>,
    #[serde(default)]
    pub fragments:         BTreeMap<String, String>,
    #[serde(default)]
    pub showcase_gallery:  bool,
    /// Which notations beyond CommonMark the page has, when it is not what
    /// the project states.
    pub markdown_notation: Option<crate::notation::MarkdownNotation>,
    /// The page frame, such as `marketing`: full width, without the
    /// generated sidebar, outline, breadcrumb, dates or adjacent pages.
    pub frame:             Option<PageFrame>,
    #[serde(default)]
    panel_sections:        Vec<String>,
    #[serde(default)]
    feature_sections:      Vec<String>,
    #[serde(default)]
    resource_sections:     Vec<String>,
    #[serde(default)]
    timeline_sections:     Vec<String>,
    #[serde(default)]
    callout_sections:      Vec<String>,
    #[serde(default)]
    term_sections:         Vec<String>,
    #[serde(default)]
    testimonial_sections:  Vec<String>,
    #[serde(default)]
    closing_sections:      Vec<String>,
    #[serde(default)]
    compact_sections:      Vec<String>,
    #[serde(default)]
    card_icons:            BTreeMap<String, CardIcon>,
    #[serde(default)]
    timeline_statuses:     BTreeMap<String, Marker>,
    #[serde(default)]
    section_styles:        BTreeMap<String, SectionStyle>,
}

/// A page frame a page may select.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PageFrame {
    /// A full-width marketing page: no sidebar, outline, breadcrumb, page
    /// dates or adjacent-page links.
    Marketing,
}

impl PageFrame {
    /// The `ga:PageFrame` individual.
    pub fn term(self) -> NamedNode {
        match self {
            Self::Marketing => {
                grapharch_core::namespace::term("MarketingFrame")
            },
        }
    }

    /// The generated regions the frame omits.
    pub fn hidden_regions(self) -> [NamedNode; 5] {
        match self {
            Self::Marketing => {
                [
                    "NavigationRegion",
                    "OutlineRegion",
                    "BreadcrumbRegion",
                    "PageDatesRegion",
                    "NeighborsRegion",
                ]
                .map(grapharch_core::namespace::term)
            },
        }
    }
}

/// The layout of one heading-identified section; every field is optional
/// and validated by the website renderer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionStyle {
    /// Card columns on wide screens, 1–4.
    columns:      Option<u8>,
    /// `plain`, `disc` or `terms` (a leading strong term beside its text)
    /// list markers.
    lists:        Option<String>,
    /// `grid`, `lead` (the first card spans two columns beside the others)
    /// or `prose` (level-three headings stay headings).
    arrangement:  Option<String>,
    /// `buttons`, full-width `block` buttons or `links` for link-only
    /// paragraphs in cards.
    card_actions: Option<String>,
    /// `muted` panel, `accent` gradient callout or a `rule` above.
    surface:      Option<String>,
    /// On the page title's section: a `narrow` or `centered` introduction.
    intro:        Option<String>,
    /// `marked`: linked cards end with their link's icon.
    card_links:   Option<String>,
    /// `hidden` (kept for assistive technology) or `centered` heading.
    heading:      Option<String>,
    /// `caption`: the section's prose as a small centred caption.
    text:         Option<String>,
    /// `half`: the section shares a row with an adjacent half section.
    width:        Option<String>,
    /// `plain`: unframed cards with accent titles.
    cards:        Option<String>,
}

/// The icon, tone and optional badge of one heading-identified card.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardIcon {
    name:  String,
    tone:  String,
    badge: Option<String>,
}

/// The icon and tone marking a timeline entry of one status.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    name: String,
    tone: String,
}

impl Hints {
    /// Without the identifiers in `others`, which other pages have.
    pub(crate) fn leave(&mut self, others: &BTreeSet<NamedNode>) {
        let other = |iri: &str| others.iter().any(|one| one.as_str() == iri);
        self.subject = self.subject.take().filter(|iri| !other(iri));
        self.fragment = self.fragment.take().filter(|iri| !other(iri));
        self.fragments.retain(|_, iri| !other(iri));
    }

    /// The presentation assertions about the page `fragment`.
    pub fn quads(
        &self,
        input: &FileInput,
        fragment: &NamedNode,
    ) -> Result<Vec<Quad>> {
        // bounded: at most SECTIONS per kind and BINDINGS per binding kind.
        let mut quads = Vec::new();
        if let Some(image) = &self.hero_image {
            let url = url::Url::parse(image).map_err(|_| {
                anyhow::anyhow!("hero_image {image:?} must be an absolute URL")
            })?;
            ensure!(
                url.scheme() == "https" && image.len() <= 4096,
                "hero_image must be an HTTPS URL of at most 4096 bytes"
            );
            quads.push(input.quad(
                fragment,
                "heroImage",
                Literal::new_simple_literal(image),
            ));
        }
        for (property, anchors) in [
            ("panelSection", &self.panel_sections),
            ("featureSection", &self.feature_sections),
            ("resourceSection", &self.resource_sections),
            ("timelineSection", &self.timeline_sections),
            ("calloutSection", &self.callout_sections),
            ("termSection", &self.term_sections),
            ("testimonialSection", &self.testimonial_sections),
            ("closingSection", &self.closing_sections),
            ("compactSection", &self.compact_sections),
        ] {
            ensure!(
                anchors.len() <= SECTIONS,
                "page exceeds {SECTIONS} values of ga:{property}"
            );
            for anchor in anchors {
                quads.push(input.quad(
                    fragment,
                    property,
                    Literal::new_simple_literal(anchor),
                ));
            }
        }
        ensure!(
            self.card_icons.len() <= BINDINGS,
            "page exceeds {BINDINGS} card icons"
        );
        for (anchor, icon) in &self.card_icons {
            let binding = Self::binding(
                input,
                fragment,
                &mut quads,
                ("card-presentation", "cardPresentation"),
                anchor,
            );
            let mut values = vec![
                ("headingAnchor", anchor.as_str()),
                ("iconName", icon.name.as_str()),
                ("iconTone", icon.tone.as_str()),
            ];
            if let Some(badge) = &icon.badge {
                values.push(("badgeLabel", badge.as_str()));
            }
            Self::literals(input, &binding, &mut quads, &values);
        }
        ensure!(
            self.section_styles.len() <= BINDINGS,
            "page exceeds {BINDINGS} section styles"
        );
        for (anchor, style) in &self.section_styles {
            let binding = Self::binding(
                input,
                fragment,
                &mut quads,
                ("section-style", "sectionStyle"),
                anchor,
            );
            let columns = style.columns.map(|columns| columns.to_string());
            let mut values = vec![("headingAnchor", anchor.as_str())];
            for (predicate, value) in [
                ("columnCount", columns.as_deref()),
                ("listMarker", style.lists.as_deref()),
                ("cardArrangement", style.arrangement.as_deref()),
                ("cardActionStyle", style.card_actions.as_deref()),
                ("sectionSurface", style.surface.as_deref()),
                ("introductionMeasure", style.intro.as_deref()),
                ("cardLinkMarker", style.card_links.as_deref()),
                ("headingDisplay", style.heading.as_deref()),
                ("proseStyle", style.text.as_deref()),
                ("sectionWidth", style.width.as_deref()),
                ("cardFrame", style.cards.as_deref()),
            ] {
                if let Some(value) = value {
                    values.push((predicate, value));
                }
            }
            Self::literals(input, &binding, &mut quads, &values);
        }
        ensure!(
            self.timeline_statuses.len() <= BINDINGS,
            "page exceeds {BINDINGS} timeline statuses"
        );
        for (label, marker) in &self.timeline_statuses {
            let binding = Self::binding(
                input,
                fragment,
                &mut quads,
                ("timeline-status", "timelineStatus"),
                label,
            );
            Self::literals(input, &binding, &mut quads, &[
                ("statusLabel", label.as_str()),
                ("iconName", marker.name.as_str()),
                ("iconTone", marker.tone.as_str()),
            ]);
        }
        Ok(quads)
    }

    /// A stable binding resource of the page, linked by `property`.
    fn binding(
        input: &FileInput,
        fragment: &NamedNode,
        quads: &mut Vec<Quad>,
        (kind, property): (&str, &str),
        key: &str,
    ) -> NamedNode {
        let binding =
            grapharch_core::dataset::identity(kind, &[fragment.as_str(), key]);
        quads.push(input.quad(fragment, property, binding.clone()));
        binding
    }

    fn literals(
        input: &FileInput,
        subject: &NamedNode,
        quads: &mut Vec<Quad>,
        values: &[(&str, &str)],
    ) {
        for (predicate, value) in values {
            quads.push(input.quad(
                subject,
                predicate,
                Literal::new_simple_literal(*value),
            ));
        }
    }
}
