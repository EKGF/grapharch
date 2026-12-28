//! The line beneath the heading of each section, which says what it lists.
use super::kind::{Kind, Part};

impl Part {
    /// What the part of a thing of `kind` lists. An overview speaks for
    /// itself.
    pub(super) const fn about(self, kind: Kind) -> Option<&'static str> {
        Some(match (self, kind) {
            (Self::Overview, _) => return None,
            (Self::Lifecycle, Kind::Story) => {
                "The states this story goes through, in order. The current \
                 state is the one the repository states."
            },
            (Self::Lifecycle, _) => {
                "The states this use case goes through, in order. The current \
                 state is the one the repository states."
            },
            (Self::UseCases, Kind::Outcome) => {
                "Use cases that aim for this outcome, or have a story that \
                 contributes to it."
            },
            (Self::UseCases, Kind::Persona) => {
                "Use cases that involve this persona, or have a story for it."
            },
            (Self::UseCases, _) => {
                "Use cases that use this data element, or have a story that \
                 does."
            },
            (Self::Outcomes, Kind::Story) => "What this story helps achieve.",
            (Self::Outcomes, Kind::Persona) => {
                "What the stories of this persona help achieve."
            },
            (Self::Outcomes, _) => {
                "What this use case is meant to achieve, who states it, and \
                 how far the stories that contribute to it are. The numbers \
                 are of the stories here and in the use cases beneath."
            },
            (Self::Personas, Kind::Story) => "Who this story is for.",
            (Self::Personas, Kind::Outcome) => {
                "Who the stories that contribute to this outcome are for."
            },
            (Self::Personas, _) => {
                "Who this use case is for, and who says so. Stories here are \
                 those of this use case and of the use cases beneath; stories \
                 in all are those of the whole website."
            },
            (Self::Stories, Kind::Outcome) => {
                "Stories that contribute to this outcome."
            },
            (Self::Stories, Kind::Persona) => "Stories for this persona.",
            (Self::Stories, Kind::DataElement) => {
                "Stories that take this data element as input or return it."
            },
            (Self::Stories, _) => {
                "What people can do in this use case. Each story is one thing \
                 a persona wants to do."
            },
            (Self::Inputs, _) => {
                "The data this story takes. Without a required data element it \
                 cannot do its work."
            },
            (Self::Outputs, _) => "The data this story returns.",
            (Self::Scenarios, Kind::Story) => {
                "Examples that say what this story returns or changes, given a \
                 dataset and a request."
            },
            (Self::Scenarios, _) => {
                "Examples that say what a story returns or changes, given a \
                 dataset and a request. Each story's page shows them in full."
            },
            (Self::Query, _) => "The query that carries out this story.",
            (Self::DataElements, Kind::Outcome) => {
                "What the stories that contribute to this outcome take as \
                 input or return."
            },
            (Self::DataElements, Kind::Persona) => {
                "What the stories of this persona take as input or return."
            },
            (Self::DataElements, _) => {
                "The data that this use case or its stories use."
            },
            (Self::Workflows, _) => {
                "Workflows of this use case and of its stories."
            },
            (Self::Datasets, _) => {
                "Datasets used in this use case or given in a scenario of one \
                 of its stories."
            },
            (Self::Ownership, _) => {
                "Where this use case is in the tree, what it consists of, and \
                 the files that say so."
            },
            (Self::Profiles, _) => {
                "The application profiles that the data of this use case is \
                 held to: its own, and those of the use cases above it."
            },
            (Self::Dependencies, Kind::Story) => {
                "Who or what this story relies on, and the stories and use \
                 cases that rely on it."
            },
            (Self::Dependencies, _) => {
                "What this use case belongs to and what uses it, and what it \
                 consists of and uses."
            },
            (Self::DataElementSets, _) => {
                "The sets of data elements that this data element belongs to."
            },
            (Self::Manifestations, _) => {
                "The terms, columns, parameters and other forms in which this \
                 data element appears."
            },
            (Self::Sightings, _) => {
                "Where a manifestation of this data element was found."
            },
            (Self::Files, _) => {
                "The files that define or describe this story, or hold its \
                 query."
            },
            (Self::Quality, Kind::UseCase) => {
                "What the repository states about this use case and everything \
                 beneath it, and what is missing."
            },
            (Self::Quality, _) => {
                "What the repository states about it, and what is missing."
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        grapharch_documentor_support::object_pages::kind::ObjectKind,
    };

    #[test]
    fn every_section_says_what_it_lists() {
        for kind in [
            Kind::UseCase,
            Kind::Story,
            Kind::Outcome,
            Kind::Persona,
            Kind::DataElement,
        ] {
            for part in &kind.parts()[1..] {
                let about = part.about(kind).unwrap();
                assert!(about.ends_with('.'), "{kind:?} {part:?}");
            }
        }
    }
}
