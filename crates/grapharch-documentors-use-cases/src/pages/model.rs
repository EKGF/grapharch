//! The use cases of a website, the tree they form and their stories.
use {
    super::{
        facts::{Facts, anonymous},
        issues::{Issues, Problem},
        kind::{Kind, NO_STEREOTYPE, ROOT},
        object::Object,
        things::stereotype,
        vocabulary::{
            SLUG,
            STORY,
            STORY_PART_OF,
            STORY_STEREOTYPE,
            UC_PART_OF,
            UC_STEREOTYPE,
            UC_USED_IN,
            USE_CASE,
        },
    },
    grapharch_documentor_support::object_pages::{
        authored::Authored,
        kind::ObjectKind,
        routes::{Segment, Segments},
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// Most use cases, and most stories, one website documents. The others, in
/// the order of their IRIs, are left out and counted.
const MAX_CASES: usize = 4096;
const MAX_STORIES: usize = 16_384;

/// One use case.
pub(super) struct UseCase {
    /// Its page; the badge is the label of its stereotype.
    pub(super) object:   Object,
    pub(super) parent:   Option<NamedNode>,
    /// Other use cases it states it is part of.
    pub(super) also_in:  Vec<NamedNode>,
    // bounded: MAX_CASES, by title.
    pub(super) children: Vec<NamedNode>,
    /// Use cases that say they are part of it as well, and are beneath
    /// another in the tree.
    // bounded: MAX_CASES, by title.
    pub(super) also_has: Vec<NamedNode>,
    // bounded: MAX_STORIES, by title.
    pub(super) stories:  Vec<NamedNode>,
}

impl UseCase {
    /// All that say they are part of it, whatever their place in the tree.
    pub(super) fn consists_of(&self) -> impl Iterator<Item = &NamedNode> {
        self.children.iter().chain(&self.also_has)
    }

    /// The last segment of its route, which names it in the addresses of
    /// what belongs to it.
    pub(super) fn segment(&self) -> &str {
        let route = self.object.route.trim_end_matches('/');
        route.rsplit('/').next().unwrap_or(route)
    }
}

/// One story, shown in the tree of the use case it is part of.
pub(super) struct Story {
    pub(super) object:    Object,
    /// The use case it is part of, then the others it is used in.
    pub(super) use_cases: Vec<NamedNode>,
}

#[derive(Default)]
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
    pub(super) fn new(
        facts: &Facts,
        authored: &Authored,
        project: &NamedNode,
        issues: &mut Issues,
    ) -> Self {
        let named = Self::named(facts, USE_CASE, MAX_CASES, |count| {
            issues.no_room(project, Kind::UseCase, MAX_CASES, count);
        });
        let known: BTreeSet<&NamedNode> = named.iter().copied().collect(); // bounded: MAX_CASES.
        let mut model = Self::default();
        let mut segments: BTreeMap<Segment, Segments> = BTreeMap::new(); // bounded: stereotypes in use.
        for iri in named {
            let case = Self::case(
                facts,
                authored,
                issues,
                &mut segments,
                &known,
                iri,
            );
            model.cases.insert(iri.clone(), case);
        }
        model.break_cycles(issues);
        model.connect();
        model.read_stories(facts, authored, project, issues);
        model.check_stereotypes(facts, issues);
        model.check_profiles(facts, issues);
        model
    }

    /// The first `most` instances of `class`, in the order of their IRIs and
    /// then of what the blank nodes say; `beyond` is told how many there are
    /// when that is more.
    fn named<'a>(
        facts: &'a Facts,
        class: &str,
        most: usize,
        beyond: impl FnOnce(usize),
    ) -> Vec<&'a NamedNode> {
        let mut found: Vec<&NamedNode> =
            facts.instances(class).iter().collect(); // bounded: the facts.
        found.sort();
        found.dedup();
        found.sort_by_cached_key(|iri| (anonymous(iri), facts.identity(iri)));
        if found.len() > most {
            beyond(found.len());
            found.truncate(most);
        }
        found
    }

    /// The name that spells the address of `iri`: its label. A blank node
    /// without one has no other name than its title.
    fn spelled<'a>(
        facts: &'a Facts,
        iri: &NamedNode,
        title: &'a str,
    ) -> Option<&'a str> {
        facts.label(iri).or_else(|| anonymous(iri).then_some(title))
    }

    fn case(
        facts: &Facts,
        authored: &Authored,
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
                if anonymous(iri) {
                    format!("use case {title:?} has no label")
                } else {
                    format!("use case {iri} has no label")
                },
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
        let parent = format!("{ROOT}{}/", group.as_str());
        let address = segments.entry(group).or_default().assign(
            authored,
            (Kind::UseCase, &parent),
            Segment::of(
                slug(facts, iri),
                Self::spelled(facts, iri, &title),
                iri,
            ),
            iri,
            &facts.identity(iri),
        );
        issues.address(facts, iri, &title, &address, "use cases ");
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
            object: Object {
                kind: Kind::UseCase,
                iri: iri.clone(),
                title,
                badge: stereotype.map(|iri| facts.title(iri)),
                route: address.route,
                home: Some(iri.clone()),
            },
            parent,
            also_in,
            children: Vec::new(),
            also_has: Vec::new(),
            stories: Vec::new(),
        }
    }

    /// Report each stereotype no collected file describes, which leaves the
    /// use cases or stories that have it with only the name in its IRI.
    fn check_stereotypes(&self, facts: &Facts, issues: &mut Issues) {
        let kinds: [(_, Vec<&NamedNode>, _); 2] = [
            // bounded: MAX_CASES and MAX_STORIES.
            (
                UC_STEREOTYPE,
                self.cases.keys().collect(),
                ("use case", "use cases"),
            ),
            (
                STORY_STEREOTYPE,
                self.stories.keys().collect(),
                ("story", "stories"),
            ),
        ];
        for (property, things, names) in kinds {
            let mut unknown: BTreeMap<&NamedNode, usize> = BTreeMap::new(); // bounded: the stereotypes in use.
            for iri in things {
                if let Some(stereotype) = facts.nodes(iri, property).next() &&
                    !facts.describes(stereotype)
                {
                    *unknown.entry(stereotype).or_default() += 1;
                }
            }
            for (stereotype, count) in unknown {
                issues.undescribed(
                    Problem::UnknownStereotype,
                    "stereotype",
                    stereotype,
                    count,
                    names,
                );
            }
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
                            case.object.title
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
                    case.object.title.to_lowercase(),
                    case.object.iri.clone(),
                    case.parent.clone(),
                )
            })
            .collect(); // bounded: MAX_CASES.
        ordered.sort();
        for (_, iri, parent) in ordered {
            for other in self.cases[&iri].also_in.clone() {
                if let Some(other) = self.cases.get_mut(&other) {
                    other.also_has.push(iri.clone());
                }
            }
            match parent.and_then(|parent| self.cases.get_mut(&parent)) {
                Some(parent) => parent.children.push(iri),
                None => self.roots.push(iri),
            }
        }
    }

    fn read_stories(
        &mut self,
        facts: &Facts,
        authored: &Authored,
        project: &NamedNode,
        issues: &mut Issues,
    ) {
        // Collisions are decided in IRI order, lists are in title order.
        let mut stories: Vec<(String, &NamedNode)> =
            Self::named(facts, STORY, MAX_STORIES, |count| {
                issues.no_room(project, Kind::Story, MAX_STORIES, count);
            })
            .into_iter()
            .map(|iri| (facts.title(iri), iri))
            .collect(); // bounded: MAX_STORIES.
        // Use cases of different stereotypes may have the same slug, and
        // so share the stories' addresses.
        let mut segments: BTreeMap<String, Segments> = BTreeMap::new(); // bounded: MAX_CASES.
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
                         page is shown in the first"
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
            let group = self.cases[&home].segment().to_owned();
            let parent = format!("{}{group}/", Kind::Story.root());
            let address = segments.entry(group).or_default().assign(
                authored,
                (Kind::Story, &parent),
                Segment::of(
                    slug(facts, iri),
                    Self::spelled(facts, iri, title),
                    iri,
                ),
                iri,
                &facts.identity(iri),
            );
            issues.address(facts, iri, title, &address, "stories ");
            self.stories.insert((*iri).clone(), Story {
                object: Object {
                    kind:  Kind::Story,
                    iri:   (*iri).clone(),
                    title: title.clone(),
                    badge: Some(
                        stereotype(facts, Kind::Story, iri)
                            .unwrap_or_else(|| Kind::Story.badge().to_owned()),
                    ),
                    route: address.route,
                    home:  Some(home),
                },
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
pub(super) fn slug<'a>(facts: &'a Facts, iri: &NamedNode) -> Option<&'a str> {
    facts.literals(iri, SLUG).next().map(oxrdf::Literal::value)
}
