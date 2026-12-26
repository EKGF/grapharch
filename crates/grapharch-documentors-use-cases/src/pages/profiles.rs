//! The application profiles that apply to each use case: those it states, and
//! those that any use case above it states.
use {
    super::{
        budget,
        facts::Facts,
        issues::{Issues, Problem},
        levels::from_the_top,
        model::Model,
        site::MAX_NAMED,
        vocabulary::{APPLICATION_PROFILE, UC_PART_OF},
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// Rows of inherited profiles that one page has.
const MOST: usize = 500;
/// Rows of them that a page has however many links the others need.
const LEAST: usize = 3;

/// One profile that applies to a use case.
pub(super) struct Applied<'a> {
    pub(super) profile: &'a NamedNode,
    /// Whether the use case states it itself.
    pub(super) own:     bool,
    /// The use cases above it that state it, by title.
    // bounded: the use cases above one.
    pub(super) from: Vec<&'a NamedNode>,
}

/// What a use case adds to the profiles from above, or where several ways up
/// meet. A use case that adds nothing shares the level above it.
struct Level {
    /// Each profile with the use case that states it, by their places.
    // bounded: the facts of one use case, or of those in one cycle.
    stated: Vec<(usize, usize)>,
    // bounded: the parents of one use case, or of those in one cycle.
    above:  BTreeSet<usize>,
}

/// Where the profiles of one use case are.
#[derive(Clone, Copy, Default)]
struct Place {
    /// `None` when no profile applies.
    level: Option<usize>,
    /// The different profiles that apply.
    count: usize,
}

/// The resources of one sort by title: their places are in that order.
struct Titled<'a> {
    // bounded: the facts.
    nodes:  Vec<&'a NamedNode>,
    // bounded: the facts.
    places: BTreeMap<&'a NamedNode, usize>,
}

impl<'a> Titled<'a> {
    fn new(facts: &Facts, nodes: BTreeSet<&'a NamedNode>) -> Self {
        let mut nodes: Vec<&NamedNode> = nodes.into_iter().collect(); // bounded: the facts.
        nodes.sort_by_cached_key(|iri| facts.title(iri).to_lowercase());
        let places = nodes
            .iter()
            .enumerate()
            .map(|(place, iri)| (*iri, place))
            .collect(); // bounded: the facts.
        Self { nodes, places }
    }
}

pub(super) struct Profiles<'a> {
    profiles: Titled<'a>,
    /// The use cases, and what they say they are part of.
    cases:    Titled<'a>,
    /// Each after those above it.
    // bounded: the use cases.
    levels: Vec<Level>,
    /// The place of each of `cases`.
    // bounded: the use cases.
    at: Vec<Place>,
    /// Links that the inherited profiles of one use case may have.
    share:    usize,
}

impl<'a> Profiles<'a> {
    /// Read each use case once, from the top down.
    pub(super) fn new(facts: &'a Facts, model: &'a Model) -> Self {
        let cases = Self::with_those_above(facts, model);
        let stated: BTreeSet<&NamedNode> = cases
            .iter()
            .flat_map(|case| facts.nodes(case, APPLICATION_PROFILE))
            .collect(); // bounded: the facts.
        let mut found = Self {
            profiles: Titled::new(facts, stated),
            cases:    Titled::new(facts, cases),
            levels:   Vec::new(),
            at:       Vec::new(),
            share:    usize::MAX,
        };
        found.at = vec![Place::default(); found.cases.nodes.len()];
        if found.profiles.nodes.is_empty() {
            return found;
        }
        let above: Vec<BTreeSet<usize>> = found
            .cases
            .nodes
            .iter()
            .map(|case| {
                facts
                    .nodes(case, UC_PART_OF)
                    .filter_map(|parent| found.cases.places.get(parent))
                    .copied()
                    .collect()
            })
            .collect(); // bounded: the facts.
        for group in from_the_top(&above) {
            found.add(facts, &above, &group);
        }
        let needs: Vec<usize> = model
            .cases
            .keys()
            .map(|case| {
                let applied = found.of(case);
                if let Some(place) = found.cases.places.get(case) {
                    found.at[*place].count = applied.len();
                }
                Self::links(applied.iter().filter(|one| !one.own).take(MOST))
            })
            .collect(); // bounded: the use cases.
        found.share = budget::share(budget::INHERITED, needs);
        found
    }

    /// The use cases of the website, and all that they say they are part of,
    /// also when no collected file defines it as a use case.
    fn with_those_above(
        facts: &'a Facts,
        model: &'a Model,
    ) -> BTreeSet<&'a NamedNode> {
        let mut known = BTreeSet::new(); // bounded: the facts.
        let mut open: Vec<&NamedNode> = model.cases.keys().collect(); // bounded: the facts.
        while let Some(case) = open.pop() {
            if known.insert(case) {
                open.extend(facts.nodes(case, UC_PART_OF));
            }
        }
        known
    }

    /// Add the use cases of one `group`: one, or all in a cycle.
    fn add(
        &mut self,
        facts: &Facts,
        above: &[BTreeSet<usize>],
        group: &[usize],
    ) {
        let stated: Vec<(usize, usize)> = group
            .iter()
            .flat_map(|case| {
                facts
                    .nodes(self.cases.nodes[*case], APPLICATION_PROFILE)
                    .map(|profile| (self.profiles.places[profile], *case))
            })
            .collect(); // bounded: the facts of one group.
        let above: BTreeSet<usize> = group
            .iter()
            .flat_map(|case| &above[*case])
            .filter_map(|parent| self.at[*parent].level)
            .collect(); // bounded: the parents of one group.
        let level = if stated.is_empty() && above.len() < 2 {
            above.first().copied()
        } else {
            self.levels.push(Level { stated, above });
            Some(self.levels.len() - 1)
        };
        for case in group {
            self.at[*case].level = level;
        }
    }

    /// How many different profiles apply to `case`.
    pub(super) fn count(&self, case: &NamedNode) -> usize {
        self.place(case).count
    }

    fn place(&self, case: &NamedNode) -> Place {
        self.cases
            .places
            .get(case)
            .map_or_else(Place::default, |place| self.at[*place])
    }

    /// Every profile that applies to `case`, each once: those it states, then
    /// the others, by title.
    pub(super) fn of(&self, case: &NamedNode) -> Vec<Applied<'a>> {
        // bounded: the levels above one use case.
        let mut open: Vec<usize> = self.place(case).level.into_iter().collect();
        let mut seen: BTreeSet<usize> = open.iter().copied().collect(); // bounded: the same.
        // bounded: the profiles above one use case.
        let mut found: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        while let Some(level) = open.pop() {
            let level = &self.levels[level];
            for (profile, by) in &level.stated {
                found.entry(*profile).or_default().insert(*by);
            }
            open.extend(
                level.above.iter().filter(|above| seen.insert(**above)),
            );
        }
        let own = self.cases.places.get(case);
        let mut applied: Vec<Applied<'a>> = found
            .into_iter()
            .map(|(profile, by)| {
                Applied {
                    profile: self.profiles.nodes[profile],
                    own:     own.is_some_and(|own| by.contains(own)),
                    from:    by
                        .iter()
                        .filter(|by| Some(*by) != own)
                        .map(|by| self.cases.nodes[*by])
                        .collect(), // bounded: the use cases above one.
                }
            })
            .collect(); // bounded: the profiles above one use case.
        applied.sort_by_key(|one| !one.own);
        applied
    }

    /// The first of [`Self::of`] that a page has room for: all that the use
    /// case states, and what the lists of the website have links for.
    pub(super) fn listed(&self, case: &NamedNode) -> Vec<Applied<'a>> {
        let mut applied = self.of(case);
        let own = applied.iter().take_while(|one| one.own).count();
        let mut known: BTreeSet<&NamedNode> = BTreeSet::new(); // bounded: `share`, and one row.
        let shown = applied[own..]
            .iter()
            .take(MOST)
            .enumerate()
            .take_while(|(row, one)| {
                known.extend(one.from.iter().copied().take(MAX_NAMED));
                known.len() <= self.share || *row < LEAST
            })
            .count();
        applied.truncate(own + shown);
        applied
    }

    /// The use cases that the rows of `applied` lead to, each once.
    fn links<'b>(applied: impl Iterator<Item = &'b Applied<'a>>) -> usize
    where 'a: 'b {
        applied
            .flat_map(|one| one.from.iter().take(MAX_NAMED))
            .collect::<BTreeSet<_>>() // bounded: the use cases above one.
            .len()
    }
}

impl Model {
    /// Report each application profile no collected file describes, which
    /// leaves it with only the name in its IRI.
    pub(super) fn check_profiles(&self, facts: &Facts, issues: &mut Issues) {
        let mut unknown: BTreeMap<&NamedNode, usize> = BTreeMap::new(); // bounded: the facts.
        for profile in self
            .cases
            .keys()
            .flat_map(|case| facts.nodes(case, APPLICATION_PROFILE))
            .filter(|profile| !facts.describes(profile))
        {
            *unknown.entry(profile).or_default() += 1;
        }
        for (profile, count) in unknown {
            issues.undescribed(
                Problem::UnknownProfile,
                "application profile",
                profile,
                count,
                ("use case", "use cases"),
            );
        }
    }
}
