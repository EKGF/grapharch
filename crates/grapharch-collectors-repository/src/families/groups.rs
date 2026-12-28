//! The families of an owner and their modules, as its `families.ttl` says.
use {
    super::{Authorities, Statements, statements::ARTGOV},
    oxrdf::NamedNode,
};

pub(super) const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const COMMENT: &str = "http://www.w3.org/2000/01/rdf-schema#comment";
const SORT_KEY: &str = "https://ekgf.org/ontology/annotation#sortKey";

/// A family, or a module of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub(super) iri:         NamedNode,
    pub(super) label:       String,
    pub(super) description: Option<String>,
    /// Sorts it in place of its label.
    sort:                   Option<String>,
}

impl Group {
    /// The group that `file` describes; one without a label has no name to
    /// show.
    fn read(file: &Statements, iri: &NamedNode) -> Option<Self> {
        Some(Self {
            label:       file.text(iri, LABEL)?,
            description: file.text(iri, COMMENT),
            sort:        file.text(iri, SORT_KEY),
            iri:         iri.clone(),
        })
    }

    fn position(&self) -> (String, String, &str) {
        let label = self.label.to_lowercase();
        (
            self.sort
                .as_ref()
                .map_or_else(|| label.clone(), |sort| sort.to_lowercase()),
            label,
            self.iri.as_str(),
        )
    }
}

/// The groups of one owner, in the order of the menu.
pub(super) struct Groups {
    // bounded: the statements of one file.
    pub(super) families:    Vec<Group>,
    /// Each with the family that it is part of.
    // bounded: as above.
    pub(super) modules: Vec<(NamedNode, Group)>,
    pub(super) authorities: Authorities,
}

impl Groups {
    pub(super) fn read(file: &Statements) -> Self {
        let mut families: Vec<Group> = file
            .instances(&format!("{ARTGOV}Family"))
            .iter()
            .filter_map(|iri| Group::read(file, iri))
            .collect(); // bounded: the statements of one file.
        families.sort_by(|a, b| a.position().cmp(&b.position()));
        let in_family = format!("{ARTGOV}inFamily");
        let mut modules: Vec<(NamedNode, Group)> = file
            .instances(&format!("{ARTGOV}Module"))
            .iter()
            .filter_map(|iri| {
                let family = file.nodes(iri, &in_family).min()?.clone();
                Some((family, Group::read(file, iri)?))
            })
            .collect(); // bounded: the statements of one file.
        modules.sort_by(|(_, a), (_, b)| a.position().cmp(&b.position()));
        let authorities =
            Authorities::read(file, families.iter().map(|family| &family.iri));
        Self { families, modules, authorities }
    }
}
