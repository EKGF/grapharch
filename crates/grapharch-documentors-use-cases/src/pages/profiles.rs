//! The application profiles that apply to each use case: those it states, and
//! those that any use case above it states.
use {
    super::{
        budget,
        facts::Facts,
        inherited::{Level, Row, Step},
        issues::{Issues, Problem},
        levels::from_the_top,
        long::Long,
        model::Model,
        relations::Relations,
        site::MAX_NAMED,
        vocabulary::{APPLICATION_PROFILE, CONFORMS_TO, UC_PART_OF},
    },
    oxrdf::{NamedNode, Term},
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
    /// The first use cases above it that state it, by title.
    // bounded: MAX_NAMED.
    pub(super) from: Vec<&'a NamedNode>,
    /// How many of these have a link.
    pub(super) linked:  usize,
    /// How many other use cases above it state it.
    pub(super) others:  usize,
}

/// Where the profiles of one use case are.
#[derive(Clone, Default)]
struct Place {
    /// `None` when no profile applies.
    level: Option<usize>,
    /// The profiles that it states itself.
    // bounded: the facts of one use case.
    own: BTreeSet<usize>,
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
        // The identity of a blank node is not the same in every build.
        nodes.sort_by_cached_key(|iri| {
            (
                facts.title(iri).to_lowercase(),
                facts.identity(iri),
            )
        });
        let places = nodes
            .iter()
            .enumerate()
            .map(|(place, iri)| (*iri, place))
            .collect(); // bounded: the facts.
        Self { nodes, places }
    }
}

/// The use cases above that one list has links to, as far as it may.
struct Links<'a> {
    // bounded: `most`.
    known: BTreeSet<&'a NamedNode>,
    most:  usize,
}

impl<'a> Links<'a> {
    fn new(most: usize) -> Self { Self { known: BTreeSet::new(), most } }

    /// Give `row` its links; whether there were enough for all it names.
    fn give(&mut self, row: &mut Applied<'a>) -> bool {
        row.linked = row
            .from
            .iter()
            .take_while(|case| {
                self.known.contains(**case) ||
                    (self.known.len() < self.most && self.known.insert(case))
            })
            .count();
        row.linked == row.from.len()
    }
}

pub(super) struct Profiles<'a> {
    profiles: Titled<'a>,
    /// The use cases, and what they say they are part of.
    cases:    Titled<'a>,
    // bounded: the use cases.
    levels:   Vec<Level>,
    /// The place of each of `cases`.
    // bounded: the use cases.
    at: Vec<Place>,
    /// Links to the use cases above that one list may have.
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
        let mut steps = Vec::new(); // bounded: the use cases.
        for group in from_the_top(&above) {
            found.add(facts, &above, &group, &mut steps);
        }
        found.levels = Level::all(&steps, MOST);
        found.share = budget::share(budget::INHERITED, found.needs(model));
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
        steps: &mut Vec<Step>,
    ) {
        let mut stated: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new(); // bounded: the facts of one group.
        for case in group {
            let own: BTreeSet<usize> = facts
                .nodes(self.cases.nodes[*case], APPLICATION_PROFILE)
                .map(|profile| self.profiles.places[profile])
                .collect(); // bounded: the facts of one use case.
            for profile in &own {
                stated.entry(*profile).or_default().insert(*case);
            }
            self.at[*case].own = own;
        }
        let above: BTreeSet<usize> = group
            .iter()
            .flat_map(|case| &above[*case])
            .filter_map(|parent| self.at[*parent].level)
            .collect(); // bounded: the parents of one group.
        let level = if stated.is_empty() && above.len() < 2 {
            above.first().copied()
        } else {
            steps.push(Step { stated, above });
            Some(steps.len() - 1)
        };
        for case in group {
            self.at[*case].level = level;
        }
    }

    /// The links that the lists of each use case need: that of its section
    /// and that of its overview.
    fn needs(&self, model: &Model) -> Vec<usize> {
        let of = |case: &NamedNode| {
            let need = |rows: Vec<Applied<'_>>| {
                rows.iter()
                    .flat_map(|row| &row.from)
                    .collect::<BTreeSet<_>>() // bounded: the use cases above one.
                    .len()
            };
            [need(self.all(case).collect()), need(self.first(case))]
        };
        // The use cases of one level that add nothing have the same lists.
        let mut known: BTreeMap<usize, [usize; 2]> = BTreeMap::new(); // bounded: the use cases.
        model
            .cases
            .keys()
            .filter_map(|case| {
                let place = self.place(case)?;
                let level = place.level?;
                Some(
                    if place.own.is_empty() {
                        *known.entry(level).or_insert_with(|| of(case))
                    } else {
                        of(case)
                    },
                )
            })
            .flatten()
            .collect() // bounded: two for each use case.
    }

    /// How many different profiles apply to `case`.
    pub(super) fn count(&self, case: &NamedNode) -> usize {
        self.level(case).map_or(0, |level| level.count)
    }

    /// How many profiles `case` states itself.
    pub(super) fn own(&self, case: &NamedNode) -> usize {
        self.place(case).map_or(0, |place| place.own.len())
    }

    fn place(&self, case: &NamedNode) -> Option<&Place> {
        self.cases.places.get(case).map(|place| &self.at[*place])
    }

    fn level(&self, case: &NamedNode) -> Option<&Level> {
        Some(&self.levels[self.place(case)?.level?])
    }

    /// The profiles that apply to `case`, each once: those it states, then
    /// the first of the others, by title.
    fn all(&self, case: &NamedNode) -> impl Iterator<Item = Applied<'a>> {
        let this = self.cases.places.get(case).copied();
        let own = self.place(case).map(|place| &place.own);
        let rows = self.level(case).map_or(&[][..], |level| &level.rows);
        let is_own =
            move |row: &Row| own.is_some_and(|own| own.contains(&row.profile));
        rows.iter()
            .filter(move |row| is_own(row))
            .map(|row| (row, true))
            .chain(
                rows.iter()
                    .filter(move |row| !is_own(row))
                    .take(MOST)
                    .map(|row| (row, false)),
            )
            .map(move |(row, own)| self.applied(row, this, own))
    }

    fn applied(
        &self,
        row: &Row,
        this: Option<usize>,
        own: bool,
    ) -> Applied<'a> {
        let from: Vec<&NamedNode> = row
            .by
            .iter()
            .filter(|by| Some(**by) != this)
            .take(MAX_NAMED)
            .map(|by| self.cases.nodes[*by])
            .collect(); // bounded: MAX_NAMED.
        Applied {
            profile: self.profiles.nodes[row.profile],
            own,
            linked: 0,
            others: row.count - usize::from(own) - from.len(),
            from,
        }
    }

    /// The rows of the overview of `case`.
    fn first(&self, case: &NamedNode) -> Vec<Applied<'a>> {
        self.all(case)
            .take(Relations::shown(self.count(case)))
            .collect() // bounded: a handful of rows.
    }

    /// The rows of the overview of `case`, with their links.
    pub(super) fn overview(&self, case: &NamedNode) -> Vec<Applied<'a>> {
        let mut links = Links::new(self.share);
        let mut rows = self.first(case);
        for row in &mut rows {
            links.give(row);
        }
        rows
    }

    /// The rows of the section of `case`, with their links: all that the use
    /// case states, and what the lists of the website have links for.
    pub(super) fn listed(&self, case: &NamedNode) -> Vec<Applied<'a>> {
        let mut links = Links::new(self.share);
        let mut others = 0;
        self.all(case)
            .map_while(|mut row| {
                let complete = links.give(&mut row);
                others += usize::from(!row.own);
                (row.own || complete || others <= LEAST).then_some(row)
            })
            .collect() // bounded: the facts of one use case, and MOST.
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
        self.check_texts(facts, issues);
    }

    /// Report each profile or standard that is a text, which names nothing
    /// that a page could show.
    fn check_texts(&self, facts: &Facts, issues: &mut Issues) {
        for (property, what) in [
            (APPLICATION_PROFILE, "application profile"),
            (CONFORMS_TO, "standard"),
        ] {
            // bounded: the facts.
            let mut texts: BTreeMap<&str, (&NamedNode, usize)> =
                BTreeMap::new();
            for case in self.cases.keys() {
                for term in facts.terms(case, property) {
                    if let Term::Literal(text) = term {
                        texts.entry(text.value()).or_insert((case, 0)).1 += 1;
                    }
                }
            }
            for (text, (case, count)) in texts {
                issues.add(
                    Problem::ProfileAsText,
                    case,
                    format!(
                        "{count} {} the {what} {:?} as a text, which no page \
                         shows",
                        if count == 1 {
                            "use case has"
                        } else {
                            "use cases have"
                        },
                        Long(text).short()
                    ),
                );
            }
        }
    }
}
