//! Who governs the families of an owner. An owner can host families of
//! another authority, so the account on the forge says nothing about it.
use {
    super::{Statements, groups::LABEL, menu::Section, statements::ARTGOV},
    oxrdf::NamedNode,
};

/// An organization that governs families, named by its label.
struct Authority {
    iri:   NamedNode,
    label: Option<String>,
}

impl Authority {
    /// By label; one without a label comes after the others.
    fn position(&self) -> (bool, String, &str) {
        (
            self.label.is_none(),
            self.label.as_deref().unwrap_or_default().to_lowercase(),
            self.iri.as_str(),
        )
    }

    fn heading(&self) -> &str {
        self.label.as_deref().unwrap_or("Unnamed authority")
    }
}

/// The authorities of one families file, in the order of their labels.
pub(super) struct Authorities {
    // bounded: the statements of one file.
    known:   Vec<Authority>,
    /// Families with an authority of each.
    // bounded: as above.
    governs: Vec<(NamedNode, NamedNode)>,
}

impl Authorities {
    /// The heading of families that state no authority, beside others that do.
    const UNGOVERNED: &'static str = "Other families";

    /// The authorities that `file` states for `families`.
    pub(super) fn read<'a>(
        file: &Statements,
        families: impl Iterator<Item = &'a NamedNode>,
    ) -> Self {
        let governed_by = format!("{ARTGOV}governedBy");
        let mut governs = Vec::new(); // bounded: the statements of one file.
        for family in families {
            for authority in file.nodes(family, &governed_by) {
                governs.push((family.clone(), authority.clone()));
            }
        }
        governs.sort();
        governs.dedup();
        let mut known: Vec<Authority> = Vec::new(); // bounded: `governs`.
        for (_, iri) in &governs {
            if !known.iter().any(|authority| authority.iri == *iri) {
                known.push(Authority {
                    iri:   iri.clone(),
                    label: file.text(iri, LABEL),
                });
            }
        }
        known.sort_by(|a, b| a.position().cmp(&b.position()));
        Self { known, governs }
    }

    fn governs(&self, authority: &Authority, family: &Section) -> bool {
        self.governs.iter().any(|(governed, by)| {
            *governed == family.group.iri && *by == authority.iri
        })
    }

    /// The authority of the website: that of its repository's family, else
    /// the one with the most of the families that are shown. Of equals it is
    /// the first by label.
    fn own(&self, families: &[Section]) -> Option<&Authority> {
        let most = |of: &dyn Fn(&Section) -> bool| {
            let mut best: Option<(usize, &Authority)> = None;
            for authority in &self.known {
                let governed =
                    |family: &&Section| self.governs(authority, family);
                if !families.iter().filter(governed).any(of) {
                    continue;
                }
                let count = families.iter().filter(governed).count();
                if best.is_none_or(|(most, _)| count > most) {
                    best = Some((count, authority));
                }
            }
            best.map(|(_, authority)| authority)
        };
        most(&Section::holds_current).or_else(|| most(&|_| true))
    }

    /// Group the shown `families`, which are in the order of the menu: those
    /// of the website's own authority first, then the others by label. Only
    /// several authorities have headings. Returns the authorities of the menu
    /// that have no name.
    pub(super) fn arrange(&self, families: &mut [Section]) -> Vec<NamedNode> {
        let own = self.own(families).map(|authority| &authority.iri);
        let mut order: Vec<&Authority> = self.known.iter().collect(); // bounded: `known`.
        order.sort_by_key(|authority| Some(&authority.iri) != own);
        // A family of several authorities is under the first of them.
        let place = |family: &Section| {
            order
                .iter()
                .position(|authority| self.governs(authority, family))
                .unwrap_or(order.len())
        };
        families.sort_by_key(place);
        let mut used: Vec<usize> = families.iter().map(place).collect(); // bounded: `families`.
        used.dedup();
        let shown: Vec<&Authority> = used
            .iter()
            .filter_map(|place| order.get(*place).copied())
            .collect(); // bounded: `known`.
        if shown.len() > 1 {
            for family in families {
                let heading = order
                    .get(place(family))
                    .map_or(Self::UNGOVERNED, |authority| authority.heading());
                family.heading = Some(heading.to_owned());
            }
        }
        shown
            .iter()
            .filter(|authority| authority.label.is_none())
            .map(|authority| authority.iri.clone())
            .collect() // bounded: `known`.
    }
}
