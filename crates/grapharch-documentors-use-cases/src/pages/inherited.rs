//! What applies at each level of the use case trees, computed once for each
//! from the level above it.
use {
    super::site::MAX_NAMED,
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
};

/// The places of one profile, and of use cases that state it.
pub(super) struct Row {
    pub(super) profile: usize,
    /// The first of them: one more than a page names, as a page does not
    /// name its own.
    // bounded: MAX_NAMED + 1.
    pub(super) by: Vec<usize>,
    /// How many there are.
    pub(super) count:   usize,
}

impl Row {
    fn new(profile: usize, by: &BTreeSet<usize>) -> Self {
        Self {
            profile,
            by: by.iter().copied().take(MAX_NAMED + 1).collect(),
            count: by.len(),
        }
    }

    /// The same profile, which `by` state as well.
    fn and(&self, by: &BTreeSet<usize>) -> Self {
        let mut first: Vec<usize> = self.by.iter().chain(by).copied().collect(); // bounded: the facts of one group.
        first.sort_unstable();
        first.truncate(MAX_NAMED + 1);
        Self {
            profile: self.profile,
            by:      first,
            count:   self.count + by.len(),
        }
    }
}

/// What a use case adds to the profiles from above, or where several ways up
/// meet. A use case that adds nothing shares the level above it.
pub(super) struct Step {
    /// Each profile with the use cases that state it.
    // bounded: the facts of one use case, or of those in one cycle.
    pub(super) stated: BTreeMap<usize, BTreeSet<usize>>,
    /// Earlier steps.
    // bounded: the parents of one use case, or of those in one cycle.
    pub(super) above: BTreeSet<usize>,
}

impl Step {
    /// The rows of the level above, and what this step adds to them.
    fn after(&self, above: &[Arc<Row>]) -> Vec<Arc<Row>> {
        let mut rows = Vec::with_capacity(above.len() + self.stated.len()); // bounded: the profiles above one use case.
        let mut stated = self.stated.iter().peekable();
        for row in above {
            while let Some((profile, by)) =
                stated.next_if(|(profile, _)| **profile < row.profile)
            {
                rows.push(Arc::new(Row::new(*profile, by)));
            }
            rows.push(
                match stated.next_if(|(profile, _)| **profile == row.profile) {
                    Some((_, by)) => Arc::new(row.and(by)),
                    None => row.clone(),
                },
            );
        }
        rows.extend(
            stated.map(|(profile, by)| Arc::new(Row::new(*profile, by))),
        );
        rows
    }

    /// The rows of the step at `place`, whose ways up may meet again: each
    /// use case counts once.
    fn meeting(steps: &[Self], place: usize) -> Vec<Arc<Row>> {
        let mut open = vec![place]; // bounded: the steps above one use case.
        let mut seen = BTreeSet::from([place]); // bounded: the same.
        // bounded: the profiles above one use case.
        let mut found: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        while let Some(step) = open.pop().map(|place| &steps[place]) {
            for (profile, by) in &step.stated {
                found.entry(*profile).or_default().extend(by);
            }
            open.extend(step.above.iter().filter(|above| seen.insert(**above)));
        }
        found
            .iter()
            .map(|(profile, by)| Arc::new(Row::new(*profile, by)))
            .collect()
    }
}

/// What applies to the use cases of one level.
pub(super) struct Level {
    /// The rows that a page can have, in order: those of the profiles that a
    /// use case of this level states, and the first of the others.
    // bounded: `most`, and the facts of one group.
    pub(super) rows: Vec<Arc<Row>>,
    /// How many different profiles apply.
    pub(super) count: usize,
}

impl Level {
    /// The level of each of `steps`, which come after those above them, with
    /// at most `most` rows of what is only inherited.
    pub(super) fn all(steps: &[Step], most: usize) -> Vec<Self> {
        let mut waiting = vec![0_usize; steps.len()]; // bounded: the use cases.
        for above in steps.iter().flat_map(|step| &step.above) {
            waiting[*above] += 1;
        }
        // All rows of a level, until those beneath it have been read.
        let mut whole: BTreeMap<usize, Vec<Arc<Row>>> = BTreeMap::new(); // bounded: the levels still read.
        let mut levels = Vec::with_capacity(steps.len()); // bounded: the use cases.
        for (place, step) in steps.iter().enumerate() {
            let mut above = step.above.iter();
            let rows = match (above.next(), above.next()) {
                (Some(_), Some(_)) => Step::meeting(steps, place),
                (Some(one), None) => {
                    step.after(whole.get(one).map_or(&[], Vec::as_slice))
                },
                _ => step.after(&[]),
            };
            for above in &step.above {
                waiting[*above] -= 1;
                if waiting[*above] == 0 {
                    whole.remove(above);
                }
            }
            let mut others = 0;
            levels.push(Self {
                count: rows.len(),
                rows:  rows
                    .iter()
                    .filter(|row| {
                        step.stated.contains_key(&row.profile) || {
                            others += 1;
                            others <= most
                        }
                    })
                    .cloned()
                    .collect(),
            });
            if waiting[place] > 0 {
                whole.insert(place, rows);
            }
        }
        levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(
        stated: &[(usize, &[usize])],
        above: impl IntoIterator<Item = usize>,
    ) -> Step {
        Step {
            stated: stated
                .iter()
                .map(|(profile, by)| (*profile, by.iter().copied().collect()))
                .collect(),
            above:  above.into_iter().collect(),
        }
    }

    fn rows(level: &Level) -> Vec<(usize, Vec<usize>, usize)> {
        level
            .rows
            .iter()
            .map(|row| (row.profile, row.by.clone(), row.count))
            .collect()
    }

    #[test]
    fn a_level_adds_to_the_one_above_it() {
        let levels = Level::all(
            &[
                step(&[(1, &[0]), (3, &[0])], []),
                step(&[(0, &[1]), (3, &[1]), (4, &[1])], [0]),
                step(&[(1, &[2])], [0]),
                // Two ways up that meet: the first level counts once.
                step(&[], [1, 2]),
            ],
            500,
        );
        assert_eq!(rows(&levels[1]), [
            (0, vec![1], 1),
            (1, vec![0], 1),
            (3, vec![0, 1], 2),
            (4, vec![1], 1),
        ]);
        assert_eq!(rows(&levels[3]), [
            (0, vec![1], 1),
            (1, vec![0, 2], 2),
            (3, vec![0, 1], 2),
            (4, vec![1], 1),
        ]);
    }

    #[test]
    fn a_level_keeps_its_own_rows_and_counts_all() {
        let own: Vec<(usize, &[usize])> =
            (0..10).map(|profile| (profile, &[0_usize][..])).collect();
        let levels = Level::all(&[step(&own, []), step(&[(9, &[1])], [0])], 3);
        assert_eq!((levels[0].rows.len(), levels[0].count), (10, 10));
        assert_eq!(levels[1].count, 10);
        assert_eq!(rows(&levels[1]), [
            (0, vec![0], 1),
            (1, vec![0], 1),
            (2, vec![0], 1),
            (9, vec![0, 1], 2),
        ]);
    }

    /// Each level is made from the one above it, however many there are.
    #[test]
    fn many_levels_name_the_first_and_count_all() {
        let steps: Vec<Step> = (0..100_000)
            .map(|place| step(&[(0, &[place])], place.checked_sub(1)))
            .collect();
        let levels = Level::all(&steps, 500);
        let last = &levels[99_999].rows[0];
        assert_eq!(last.count, 100_000);
        assert_eq!(last.by, (0..=MAX_NAMED).collect::<Vec<_>>());
    }
}
