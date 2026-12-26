//! The kinds of thing that have pages of their own, and the parts each is
//! described in.
use super::routes::ROOT;

/// A kind of thing with a page of its own and one page for each part of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    UseCase,
    Story,
    Outcome,
    Persona,
    DataElement,
}

impl Kind {
    /// The first route segment of its pages.
    pub(super) const fn root(self) -> &'static str {
        match self {
            Self::UseCase => ROOT,
            Self::Story => "story/",
            Self::Outcome => "outcome/",
            Self::Persona => "persona/",
            Self::DataElement => "data-element/",
        }
    }

    /// What one is called in a sentence.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::UseCase => "use case",
            Self::Story => "story",
            Self::Outcome => "outcome",
            Self::Persona => "persona",
            Self::DataElement => "data element",
        }
    }

    /// What the badge of a thing says when nothing more is known about it.
    pub(super) const fn badge(self) -> &'static str {
        match self {
            Self::UseCase => "Use Case",
            Self::Story => "Story",
            Self::Outcome => "Outcome",
            Self::Persona => "Persona",
            Self::DataElement => "Data Element",
        }
    }

    pub(super) const fn plural(self) -> &'static str {
        match self {
            Self::UseCase => "use cases",
            Self::Story => "stories",
            Self::Outcome => "outcomes",
            Self::Persona => "personas",
            Self::DataElement => "data elements",
        }
    }

    /// The class of the page about the thing itself.
    pub(super) const fn page_class(self) -> &'static str {
        match self {
            Self::UseCase => "UseCasePage",
            Self::Story => "StoryPage",
            Self::Outcome => "OutcomePage",
            Self::Persona => "PersonaPage",
            Self::DataElement => "DataElementPage",
        }
    }

    /// The website section its pages belong to.
    pub(super) const fn section(self) -> &'static str {
        match self {
            Self::DataElement => "DataElementsSection",
            _ => "UseCasesSection",
        }
    }

    /// The parts it is described in, in the order of its rail.
    pub(super) const fn parts(self) -> &'static [Part] {
        match self {
            Self::UseCase => {
                &[
                    Part::Overview,
                    Part::Lifecycle,
                    Part::Outcomes,
                    Part::Personas,
                    Part::Stories,
                    Part::Scenarios,
                    Part::DataElements,
                    Part::Workflows,
                    Part::Datasets,
                    Part::Ownership,
                    Part::Profiles,
                    Part::Dependencies,
                    Part::Quality,
                ]
            },
            Self::Story => {
                &[
                    Part::Overview,
                    Part::Lifecycle,
                    Part::Personas,
                    Part::Outcomes,
                    Part::Inputs,
                    Part::Outputs,
                    Part::Scenarios,
                    Part::Query,
                    Part::Dependencies,
                    Part::Files,
                    Part::Quality,
                ]
            },
            Self::Outcome => {
                &[
                    Part::Overview,
                    Part::UseCases,
                    Part::Stories,
                    Part::Personas,
                    Part::DataElements,
                ]
            },
            Self::Persona => {
                &[
                    Part::Overview,
                    Part::UseCases,
                    Part::Stories,
                    Part::Outcomes,
                    Part::DataElements,
                ]
            },
            Self::DataElement => {
                &[
                    Part::Overview,
                    Part::UseCases,
                    Part::Stories,
                    Part::DataElementSets,
                    Part::Manifestations,
                    Part::Sightings,
                ]
            },
        }
    }
}

/// One part of a thing: a page and a rail entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Overview,
    Lifecycle,
    UseCases,
    Outcomes,
    Personas,
    Stories,
    Inputs,
    Outputs,
    Scenarios,
    Query,
    DataElements,
    Workflows,
    Datasets,
    Ownership,
    Profiles,
    Dependencies,
    DataElementSets,
    Manifestations,
    Sightings,
    Files,
    Quality,
}

impl Part {
    /// The line of Markdown that starts the part.
    pub(super) fn heading(self) -> String { format!("## {}", self.label()) }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Lifecycle => "Lifecycle",
            Self::UseCases => "Use Cases",
            Self::Outcomes => "Outcomes",
            Self::Personas => "Personas",
            Self::Stories => "Stories",
            Self::Inputs => "Inputs",
            Self::Outputs => "Outputs",
            Self::Scenarios => "Scenarios",
            Self::Query => "Query",
            Self::DataElements => "Data Elements",
            Self::Workflows => "Workflows",
            Self::Datasets => "Datasets",
            Self::Ownership => "Ownership",
            Self::Profiles => "Profiles",
            Self::Dependencies => "Dependencies",
            Self::DataElementSets => "Data Element Sets",
            Self::Manifestations => "Manifestations",
            Self::Sightings => "Sightings",
            Self::Files => "Files",
            Self::Quality => "Quality",
        }
    }

    /// The part's route beneath the page of its thing. No slug is `-`, so a
    /// part never has the address of another thing.
    pub(super) const fn segment(self) -> &'static str {
        match self {
            Self::Overview => "",
            Self::Lifecycle => "-/lifecycle/",
            Self::UseCases => "-/use-cases/",
            Self::Outcomes => "-/outcomes/",
            Self::Personas => "-/personas/",
            Self::Stories => "-/stories/",
            Self::Inputs => "-/inputs/",
            Self::Outputs => "-/outputs/",
            Self::Scenarios => "-/scenarios/",
            Self::Query => "-/query/",
            Self::DataElements => "-/data-elements/",
            Self::Workflows => "-/workflows/",
            Self::Datasets => "-/datasets/",
            Self::Ownership => "-/ownership/",
            Self::Profiles => "-/profiles/",
            Self::Dependencies => "-/dependencies/",
            Self::DataElementSets => "-/data-element-sets/",
            Self::Manifestations => "-/manifestations/",
            Self::Sightings => "-/sightings/",
            Self::Files => "-/files/",
            Self::Quality => "-/quality/",
        }
    }

    /// The part's route when the thing's own page is at `route`.
    pub(super) fn beneath(self, route: &str) -> String {
        format!("{route}{}", self.segment())
    }
}

#[cfg(test)]
mod tests {
    use {super::*, std::collections::BTreeSet};

    #[test]
    fn every_kind_opens_with_its_overview_and_no_two_parts_share_an_address() {
        for kind in [
            Kind::UseCase,
            Kind::Story,
            Kind::Outcome,
            Kind::Persona,
            Kind::DataElement,
        ] {
            let parts = kind.parts();
            assert_eq!(parts[0], Part::Overview);
            let segments: BTreeSet<_> =
                parts.iter().map(|part| part.segment()).collect();
            assert_eq!(segments.len(), parts.len(), "{kind:?}");
            assert!(parts[1..].iter().all(|part| {
                part.segment().starts_with("-/") &&
                    part.segment().ends_with('/')
            }));
        }
    }
}
