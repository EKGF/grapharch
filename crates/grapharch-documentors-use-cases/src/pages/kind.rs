//! The kinds of thing that have pages of their own, and the parts each is
//! described in.
use {
    super::vocabulary::{DATA_ELEMENT, OUTCOME, PERSONA, STORY, USE_CASE},
    grapharch_documentor_support::object_pages::kind::{
        ObjectKind,
        ObjectPart,
    },
};

/// The route of the Use cases chapter.
pub(super) const ROOT: &str = "uc/";
/// The route segment of a use case without a stereotype.
pub(super) const NO_STEREOTYPE: &str = "use-case";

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
    /// The kinds, the one whose pages matter most first.
    pub(super) const ORDER: [Self; 5] = [
        Self::UseCase,
        Self::Story,
        Self::Persona,
        Self::Outcome,
        Self::DataElement,
    ];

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

    /// One of them in a sentence, with its article.
    pub(super) const fn one(self) -> &'static str {
        match self {
            Self::UseCase => "a use case",
            Self::Story => "a story",
            Self::Outcome => "an outcome",
            Self::Persona => "a persona",
            Self::DataElement => "a data element",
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

    /// The class of the EKGF ontologies whose instances are of this kind.
    pub(super) const fn class(self) -> &'static str {
        match self {
            Self::UseCase => USE_CASE,
            Self::Story => STORY,
            Self::Outcome => OUTCOME,
            Self::Persona => PERSONA,
            Self::DataElement => DATA_ELEMENT,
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
}

impl ObjectKind for Kind {
    type Part = Part;

    const DOCUMENTOR: &'static str = "use-case";

    fn root(&self) -> &str {
        match self {
            Self::UseCase => ROOT,
            Self::Story => "story/",
            Self::Outcome => "outcome/",
            Self::Persona => "persona/",
            Self::DataElement => "data-element/",
        }
    }

    fn parts(&self) -> &[Part] {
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

impl ObjectPart for Part {
    const OVERVIEW: Self = Self::Overview;

    fn label(&self) -> &'static str {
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

    fn segment(&self) -> &'static str {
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
