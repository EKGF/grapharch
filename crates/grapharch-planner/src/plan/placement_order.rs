//! The order of a publication's placements. A project numbers its own, and
//! these numbers are compared only with each other: the placements that
//! GraphArch makes, such as one for each page, fit around them.
use {
    anyhow::{Context, Result, ensure},
    grapharch_core::dataset::is_identity,
    oxrdf::NamedNode,
};

/// The placements of one profile, each with a different order.
pub(super) struct PlacementOrder(
    // bounded: the pages of one publication.
    Vec<(u32, NamedNode)>,
);

impl PlacementOrder {
    /// Order the placements of `profile`. At the same number, that of the
    /// project goes first; those after it get the next free numbers.
    pub(super) fn of(
        profile: &NamedNode,
        mut placements: Vec<(u32, NamedNode)>,
    ) -> Result<Self> {
        placements.sort_by_cached_key(|(order, placement)| {
            (*order, is_identity(placement), placement.clone())
        });
        for pair in placements.windows(2) {
            ensure!(
                pair[0].0 != pair[1].0 || is_identity(&pair[1].1),
                "profile {profile} has ambiguous placement order {}",
                pair[0].0
            );
        }
        let mut next = 0;
        for (order, _) in &mut placements {
            *order = next.max(*order);
            next = order
                .checked_add(1)
                .with_context(|| format!("{profile} has no order left"))?;
        }
        Ok(Self(placements))
    }

    pub(super) fn into_placements(self) -> Vec<(u32, NamedNode)> { self.0 }
}

#[cfg(test)]
mod tests {
    use {super::*, grapharch_core::dataset::identity};

    fn named(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:harbour:{name}"))
    }

    #[test]
    fn the_numbers_of_a_project_leave_room_for_those_of_grapharch() {
        let page = |name| identity("website-placement", &[name]);
        let placed = PlacementOrder::of(&named("profile"), vec![
            (1, page("a")),
            (2, page("b")),
            (1, named("own")),
            (900, named("last")),
        ])
        .unwrap()
        .into_placements();
        assert_eq!(placed, [
            (1, named("own")),
            (2, page("a")),
            (3, page("b")),
            (900, named("last")),
        ]);
    }

    #[test]
    fn a_project_gives_each_of_its_placements_a_number() {
        let placed = PlacementOrder::of(&named("profile"), vec![
            (4, named("one")),
            (4, named("two")),
        ]);
        assert!(placed.is_err());
    }
}
