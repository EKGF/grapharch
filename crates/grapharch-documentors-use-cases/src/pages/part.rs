//! The parts a use case is described in, one page and one rail entry each.
use {
    super::{
        contents::Contents,
        facts::Facts,
        model::UseCase,
        quality::Quality,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Overview,
    Lifecycle,
    Outcomes,
    Personas,
    Stories,
    Scenarios,
    DataElements,
    Workflows,
    Datasets,
    Ownership,
    Profiles,
    Dependencies,
    Quality,
}

impl Part {
    pub(super) const ALL: [Self; 13] = [
        Self::Overview,
        Self::Lifecycle,
        Self::Outcomes,
        Self::Personas,
        Self::Stories,
        Self::Scenarios,
        Self::DataElements,
        Self::Workflows,
        Self::Datasets,
        Self::Ownership,
        Self::Profiles,
        Self::Dependencies,
        Self::Quality,
    ];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Lifecycle => "Lifecycle",
            Self::Outcomes => "Outcomes",
            Self::Personas => "Personas",
            Self::Stories => "Stories",
            Self::Scenarios => "Scenarios",
            Self::DataElements => "Data Elements",
            Self::Workflows => "Workflows",
            Self::Datasets => "Datasets",
            Self::Ownership => "Ownership",
            Self::Profiles => "Profiles",
            Self::Dependencies => "Dependencies",
            Self::Quality => "Quality",
        }
    }

    /// The part's route beneath its use case.
    pub(super) const fn segment(self) -> &'static str {
        match self {
            Self::Overview => "",
            Self::Lifecycle => "lifecycle/",
            Self::Outcomes => "outcomes/",
            Self::Personas => "personas/",
            Self::Stories => "stories/",
            Self::Scenarios => "scenarios/",
            Self::DataElements => "data-elements/",
            Self::Workflows => "workflows/",
            Self::Datasets => "datasets/",
            Self::Ownership => "ownership/",
            Self::Profiles => "profiles/",
            Self::Dependencies => "dependencies/",
            Self::Quality => "quality/",
        }
    }

    pub(super) fn route(self, case: &UseCase) -> String {
        format!("{}{}", case.route, self.segment())
    }

    /// The identity of the part's page.
    pub(super) fn page(self, project: &str, case: &NamedNode) -> NamedNode {
        identity("use-case-page", &[
            project,
            case.as_str(),
            self.segment(),
        ])
    }

    fn order(self) -> u32 {
        Self::ALL
            .iter()
            .position(|part| *part == self)
            .unwrap_or_default() as u32
    }
}

/// The rail entry of one part: what it counts and whether it has a page.
pub(super) struct Entry {
    pub(super) part:  Part,
    pub(super) count: Option<usize>,
    pub(super) note:  Option<String>,
    pub(super) shown: bool,
}

/// The rail every page of one use case shows.
pub(super) struct Rail {
    iri:                NamedNode,
    pub(super) entries: Vec<Entry>, // bounded: Part::ALL.
}

impl Rail {
    pub(super) fn new(
        project: &str,
        facts: &Facts,
        case: &UseCase,
        contents: &Contents,
        quality: &Quality,
    ) -> Self {
        let entries = Part::ALL
            .map(|part| {
                let count = match part {
                    Part::Overview | Part::Quality => None,
                    Part::Lifecycle => Some(contents.states.len()),
                    Part::Outcomes => Some(contents.outcomes.len()),
                    Part::Personas => Some(contents.personas.len()),
                    Part::Stories => Some(case.stories.len()),
                    Part::Scenarios => Some(contents.scenarios.len()),
                    Part::DataElements => Some(contents.elements.len()),
                    Part::Workflows => Some(contents.workflows.len()),
                    Part::Datasets => Some(contents.datasets.len()),
                    Part::Ownership => {
                        Some(case.children.len() + contents.sets.len())
                    },
                    Part::Profiles => Some(contents.profiles.len()),
                    Part::Dependencies => {
                        Some(contents.uses.len() + contents.used_by.len())
                    },
                };
                let note = match part {
                    Part::Lifecycle => {
                        contents
                            .states
                            .iter()
                            .find(|state| state.current)
                            .map(|state| facts.title(&state.iri))
                    },
                    Part::Quality => Some(quality.summary()),
                    _ => None,
                };
                Entry {
                    part,
                    count: count.filter(|_| note.is_none()),
                    note,
                    // Ownership also names the files, so it is never empty.
                    shown: part == Part::Ownership ||
                        count.is_none_or(|count| count > 0),
                }
            })
            .into();
        Self {
            iri: identity("use-case-rail", &[project, case.iri.as_str()]),
            entries,
        }
    }

    pub(super) fn shows(&self, part: Part) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.part == part && entry.shown)
    }

    fn entry(&self, part: Part) -> NamedNode {
        identity("use-case-rail-entry", &[
            self.iri.as_str(),
            part.label(),
        ])
    }

    /// State the rail and its entries once.
    pub(super) async fn write(
        &self,
        stream: &mut ContributionStream,
        project: &str,
        case: &UseCase,
    ) -> Result<()> {
        let rdf_type = NamedNode::new_unchecked(RDF_TYPE);
        let label = NamedNode::new_unchecked(
            "http://www.w3.org/2000/01/rdf-schema#label",
        );
        let mut facts: Vec<(NamedNode, NamedNode, Term)> = vec![
            // bounded: six facts for each part.
            (
                self.iri.clone(),
                rdf_type.clone(),
                term("PageRail").into(),
            ),
            (
                self.iri.clone(),
                label.clone(),
                Literal::new_simple_literal(format!("Parts of {}", case.title))
                    .into(),
            ),
        ];
        for entry in &self.entries {
            let iri = self.entry(entry.part);
            facts.extend([
                (
                    self.iri.clone(),
                    term("railEntry"),
                    iri.clone().into(),
                ),
                (
                    iri.clone(),
                    rdf_type.clone(),
                    term("RailEntry").into(),
                ),
                (
                    iri.clone(),
                    label.clone(),
                    Literal::new_simple_literal(entry.part.label()).into(),
                ),
                (
                    iri.clone(),
                    term("sectionOrder"),
                    Literal::from(entry.part.order()).into(),
                ),
            ]);
            if let Some(count) = entry.count {
                facts.push((
                    iri.clone(),
                    term("entryCount"),
                    Literal::new_typed_literal(
                        count.to_string(),
                        NamedNode::new_unchecked(
                            "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
                        ),
                    )
                    .into(),
                ));
            }
            if let Some(note) = &entry.note {
                facts.push((
                    iri.clone(),
                    term("entryNote"),
                    Literal::new_simple_literal(note).into(),
                ));
            }
            if entry.shown {
                facts.push((
                    iri,
                    term("entryPage"),
                    entry.part.page(project, &case.iri).into(),
                ));
            }
        }
        for (subject, predicate, object) in facts {
            stream
                .write(Quad::new(
                    subject,
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(())
    }

    /// The facts that show the rail on `page`, in `part`.
    pub(super) fn on(
        &self,
        part: Part,
        case: &UseCase,
    ) -> Vec<(NamedNode, Term)> {
        let mut facts = vec![
            // bounded: three facts.
            (term("pageRail"), self.iri.clone().into()),
            (term("currentRailEntry"), self.entry(part).into()),
        ];
        if let Some(stereotype) = &case.stereotype {
            facts.push((
                term("titleBadge"),
                Literal::new_simple_literal(stereotype).into(),
            ));
        }
        facts
    }
}
