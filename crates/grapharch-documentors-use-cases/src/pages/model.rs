//! The use cases of a website, the tree they form and their stories.
use {
    super::{
        facts::{Facts, anonymous},
        issues::{Issues, Problem},
        routes::{NO_STEREOTYPE, ROOT, Segment, Segments},
        vocabulary::{
            SLUG,
            STORY,
            STORY_PART_OF,
            UC_PART_OF,
            UC_STEREOTYPE,
            UC_USED_IN,
            USE_CASE,
        },
    },
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// Most use cases, and most stories, one website documents.
const MAX_CASES: usize = 4096;
const MAX_STORIES: usize = 16_384;

/// One use case.
pub(super) struct UseCase {
    pub(super) iri:        NamedNode,
    pub(super) title:      String,
    /// The label of its stereotype.
    pub(super) stereotype: Option<String>,
    pub(super) route:      String,
    pub(super) parent:     Option<NamedNode>,
    /// Other use cases it states it is part of.
    pub(super) also_in:    Vec<NamedNode>,
    // bounded: MAX_CASES, by title.
    pub(super) children:   Vec<NamedNode>,
    // bounded: MAX_STORIES, by title.
    pub(super) stories:    Vec<NamedNode>,
}

/// One story, whose page is beneath the use case it belongs to.
pub(super) struct Story {
    pub(super) iri:       NamedNode,
    pub(super) title:     String,
    pub(super) route:     String,
    pub(super) use_case:  NamedNode,
    /// The use case it is part of, then the others it is used in.
    pub(super) use_cases: Vec<NamedNode>,
}

pub(super) struct Model {
    // bounded: MAX_CASES.
    pub(super) cases:     BTreeMap<NamedNode, UseCase>,
    // bounded: MAX_STORIES.
    pub(super) stories:   BTreeMap<NamedNode, Story>,
    /// Stories that are part of no use case of the website.
    pub(super) unclaimed: Vec<NamedNode>,
    /// Use cases that are part of no other, by title.
    pub(super) roots:     Vec<NamedNode>,
}

impl Model {
    pub(super) fn new(facts: &Facts, issues: &mut Issues) -> Result<Self> {
        let known: BTreeSet<&NamedNode> = facts
            .instances(USE_CASE)
            .iter()
            .filter(|node| !anonymous(node))
            .collect(); // bounded: MAX_CASES, checked below.
        ensure!(
            known.len() <= MAX_CASES,
            "a website documents at most {MAX_CASES} use cases, not {}",
            known.len()
        );
        let mut model = Self {
            cases:     BTreeMap::new(),
            stories:   BTreeMap::new(),
            unclaimed: Vec::new(),
            roots:     Vec::new(),
        };
        let mut segments: BTreeMap<Segment, Segments> = BTreeMap::new(); // bounded: stereotypes in use.
        for iri in &known {
            let case = Self::case(facts, issues, &mut segments, &known, iri);
            model.cases.insert((*iri).clone(), case);
        }
        model.check_stereotypes(facts, issues);
        model.break_cycles(issues);
        model.connect();
        model.read_stories(facts, issues)?;
        Ok(model)
    }

    fn case(
        facts: &Facts,
        issues: &mut Issues,
        segments: &mut BTreeMap<Segment, Segments>,
        known: &BTreeSet<&NamedNode>,
        iri: &NamedNode,
    ) -> UseCase {
        let title = facts.title(iri);
        if facts.label(iri).is_none() {
            issues.add(
                Problem::NoLabel,
                iri,
                format!("use case {iri} has no label"),
            );
        }
        let stereotype = facts.nodes(iri, UC_STEREOTYPE).next();
        if stereotype.is_none() {
            issues.add(
                Problem::NoStereotype,
                iri,
                format!("use case {title:?} states no stereotype"),
            );
        }
        let group = stereotype.map_or_else(
            || Segment::of(Some(NO_STEREOTYPE), None, iri),
            |stereotype| {
                Segment::of(
                    slug(facts, stereotype),
                    facts.label(stereotype),
                    stereotype,
                )
            },
        );
        let (segment, taken) =
            segments.entry(group.clone()).or_default().assign(
                Segment::of(slug(facts, iri), facts.label(iri), iri),
                iri,
            );
        if let Some(owner) = taken {
            issues.add(
                Problem::SlugCollision,
                iri,
                format!(
                    "use cases {:?} and {title:?} have the same stereotype \
                     and slug; {title:?} is at {ROOT}{}/{}/",
                    facts.title(&owner),
                    group.as_str(),
                    segment.as_str()
                ),
            );
        }
        for user in facts.nodes(iri, UC_USED_IN) {
            if !known.contains(user) {
                issues.add(
                    Problem::UnknownUser,
                    iri,
                    format!(
                        "use case {title:?} is used in {user}, which no \
                         collected file defines as a use case"
                    ),
                );
            }
        }
        let mut parents = Vec::new(); // bounded: MAX_CASES.
        for parent in facts.nodes(iri, UC_PART_OF) {
            if known.contains(parent) && parent != iri {
                parents.push(parent.clone());
            } else {
                issues.add(
                    if parent == iri {
                        Problem::ParentCycle
                    } else {
                        Problem::UnknownParent
                    },
                    iri,
                    format!(
                        "use case {title:?} is part of {parent}, which {}",
                        if parent == iri {
                            "is itself"
                        } else {
                            "no collected file defines as a use case"
                        }
                    ),
                );
            }
        }
        let mut parents = parents.into_iter();
        let parent = parents.next();
        let also_in: Vec<_> = parents.collect(); // bounded: MAX_CASES.
        if let (Some(parent), false) = (&parent, also_in.is_empty()) {
            issues.add(
                Problem::SeveralParents,
                iri,
                format!(
                    "use case {title:?} is part of {} use cases; the tree \
                     shows it beneath {:?}",
                    also_in.len() + 1,
                    facts.title(parent)
                ),
            );
        }
        UseCase {
            iri: iri.clone(),
            title,
            stereotype: stereotype.map(|iri| facts.title(iri)),
            route: format!("{ROOT}{}/{}/", group.as_str(), segment.as_str()),
            parent,
            also_in,
            children: Vec::new(),
            stories: Vec::new(),
        }
    }

    /// Report each stereotype no collected file describes, which leaves the
    /// use cases that have it with only the name in its IRI.
    fn check_stereotypes(&self, facts: &Facts, issues: &mut Issues) {
        let mut unknown: BTreeMap<&NamedNode, usize> = BTreeMap::new(); // bounded: MAX_CASES.
        for iri in self.cases.keys() {
            if let Some(stereotype) = facts.nodes(iri, UC_STEREOTYPE).next() &&
                !facts.describes(stereotype)
            {
                *unknown.entry(stereotype).or_default() += 1;
            }
        }
        for (stereotype, count) in unknown {
            issues.add(
                Problem::UnknownStereotype,
                stereotype,
                format!(
                    "{count} use case{} the stereotype {}, which no collected \
                     file describes",
                    if count == 1 { " has" } else { "s have" },
                    stereotype.as_str()
                ),
            );
        }
    }

    /// Make a use case whose ancestors lead back to it a root.
    fn break_cycles(&mut self, issues: &mut Issues) {
        let all: Vec<NamedNode> = self.cases.keys().cloned().collect(); // bounded: MAX_CASES.
        let mut checked = BTreeSet::new(); // bounded: MAX_CASES.
        for start in all {
            let mut path = BTreeSet::new(); // bounded: MAX_CASES.
            let mut cursor = Some(start);
            while let Some(iri) = cursor {
                if checked.contains(&iri) {
                    break;
                }
                let Some(case) = self.cases.get_mut(&iri) else {
                    break
                };
                path.insert(iri.clone());
                if case
                    .parent
                    .as_ref()
                    .is_some_and(|parent| path.contains(parent))
                {
                    issues.add(
                        Problem::ParentCycle,
                        &iri,
                        format!(
                            "use case {:?} is, through its parents, part of \
                             itself; the tree shows it at the top",
                            case.title
                        ),
                    );
                    case.parent = None;
                }
                cursor = case.parent.clone();
            }
            checked.append(&mut path);
        }
    }

    fn connect(&mut self) {
        let mut ordered: Vec<(String, NamedNode, Option<NamedNode>)> = self
            .cases
            .values()
            .map(|case| {
                (
                    case.title.to_lowercase(),
                    case.iri.clone(),
                    case.parent.clone(),
                )
            })
            .collect(); // bounded: MAX_CASES.
        ordered.sort();
        for (_, iri, parent) in ordered {
            match parent.and_then(|parent| self.cases.get_mut(&parent)) {
                Some(parent) => parent.children.push(iri),
                None => self.roots.push(iri),
            }
        }
    }

    fn read_stories(
        &mut self,
        facts: &Facts,
        issues: &mut Issues,
    ) -> Result<()> {
        let mut stories: Vec<(String, &NamedNode)> = facts
            .instances(STORY)
            .iter()
            .filter(|node| !anonymous(node))
            .map(|iri| (facts.title(iri), iri))
            .collect(); // bounded: MAX_STORIES, checked below.
        ensure!(
            stories.len() <= MAX_STORIES,
            "a website documents at most {MAX_STORIES} stories, not {}",
            stories.len()
        );
        // Collisions are decided in IRI order, lists are in title order.
        stories.sort_by_key(|(_, iri)| *iri);
        let mut segments: BTreeMap<NamedNode, Segments> = BTreeMap::new(); // bounded: MAX_CASES.
        for (title, iri) in &stories {
            let mut use_cases = Vec::new(); // bounded: MAX_CASES.
            let homes = facts.nodes(iri, STORY_PART_OF);
            for case in homes.chain(facts.nodes(iri, UC_USED_IN)) {
                if self.cases.contains_key(case) {
                    if !use_cases.contains(case) {
                        use_cases.push(case.clone());
                    }
                } else {
                    issues.add(
                        Problem::UnknownStoryUseCase,
                        iri,
                        format!(
                            "story {title:?} names {case}, which no collected \
                             file defines as a use case"
                        ),
                    );
                }
            }
            let mut homes = facts
                .nodes(iri, STORY_PART_OF)
                .filter(|case| self.cases.contains_key(*case));
            let home = homes.next().cloned();
            if homes.next().is_some() {
                issues.add(
                    Problem::StorySeveralUseCases,
                    iri,
                    format!(
                        "story {title:?} is part of several use cases; its \
                         page is beneath the first"
                    ),
                );
            }
            let Some(home) = home else {
                issues.add(Problem::StoryWithoutUseCase, iri, match use_cases
                    .first()
                {
                    Some(case) => {
                        format!(
                            "story {title:?} is used in {:?} but does not say \
                             which use case it is part of",
                            facts.title(case)
                        )
                    },
                    None => {
                        format!("story {title:?} is part of no use case")
                    },
                });
                self.unclaimed.push((*iri).clone());
                continue;
            };
            let (segment, taken) =
                segments.entry(home.clone()).or_default().assign(
                    Segment::of(slug(facts, iri), facts.label(iri), iri),
                    iri,
                );
            if let Some(owner) = taken {
                issues.add(
                    Problem::SlugCollision,
                    iri,
                    format!(
                        "stories {:?} and {title:?} of one use case have the \
                         same slug; {title:?} is at {}/",
                        facts.title(&owner),
                        segment.as_str()
                    ),
                );
            }
            self.stories.insert((*iri).clone(), Story {
                iri: (*iri).clone(),
                title: title.clone(),
                route: format!(
                    "{}stories/{}/",
                    self.cases[&home].route,
                    segment.as_str()
                ),
                use_case: home,
                use_cases,
            });
        }
        stories.sort_by_cached_key(|(title, iri)| {
            (title.to_lowercase(), (*iri).clone())
        });
        for (_, iri) in stories {
            let Some(story) = self.stories.get(iri) else {
                continue
            };
            for case in &story.use_cases {
                if let Some(case) = self.cases.get_mut(case) {
                    case.stories.push(iri.clone());
                }
            }
        }
        Ok(())
    }

    /// The use cases above `case`, from the root down to its parent.
    pub(super) fn ancestors(&self, case: &UseCase) -> Vec<&UseCase> {
        let mut ancestors = Vec::new(); // bounded: MAX_CASES; cycles are broken.
        let mut cursor = case.parent.as_ref();
        while let Some(parent) = cursor.and_then(|iri| self.cases.get(iri)) {
            ancestors.push(parent);
            cursor = parent.parent.as_ref();
        }
        ancestors.reverse();
        ancestors
    }
}

/// The slug a resource states, the first in value order.
fn slug<'a>(facts: &'a Facts, iri: &NamedNode) -> Option<&'a str> {
    facts.literals(iri, SLUG).next().map(oxrdf::Literal::value)
}
