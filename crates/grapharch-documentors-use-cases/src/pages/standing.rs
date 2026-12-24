//! How complete the statements about each use case and everything beneath it
//! are: questions that count facts, never a judgement. They are asked once
//! of each use case and story of the website.
use {
    super::{
        beneath::MOST,
        contents::{Contents, elements, outcomes},
        facts::Facts,
        kind::Kind,
        lifecycle::{Phases, Progress, current_states},
        list::List,
        model::{Model, UseCase},
        order::Order,
        quality::{described, implemented},
        share::{Count, Early, Score},
        things::stereotype,
        vocabulary::{HAS_SCENARIO, STORY_INPUT, STORY_OUTPUT, STORY_PERSONA},
    },
    oxrdf::NamedNode,
    std::{collections::BTreeMap, ops::Range},
};

/// Things that one question names as not meeting it.
pub(super) const NAMED: usize = super::site::MAX_NAMED;

/// Questions that are one part of the score.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Described,
    Tested,
}

/// Whether one thing meets a question, and what is asked it.
enum Meets {
    Case(fn(&Facts, &UseCase, &Contents) -> bool),
    Story(fn(&Facts, &NamedNode) -> bool),
    /// Asked only of a story that is not known to be in its first phase.
    /// With what one story and several do that meet it.
    LaterStory(fn(&Facts, &NamedNode) -> bool, [&'static str; 2]),
}

/// One question, asked of each use case or of each story.
pub(super) struct Question {
    pub(super) name:  &'static str,
    pub(super) asks:  &'static str,
    pub(super) group: Group,
    meets:            Meets,
}

impl Question {
    /// Whether it is asked only of stories that are past planning.
    pub(super) fn is_later(&self) -> bool {
        matches!(self.meets, Meets::LaterStory(..))
    }
}

pub(super) const QUESTIONS: [Question; 12] = [
    Question {
        name:  "Use cases have a stereotype",
        asks:  "Does each say what kind of use case it is?",
        group: Group::Described,
        meets: Meets::Case(|_, case, _| case.object.badge.is_some()),
    },
    Question {
        name:  "Use cases are described",
        asks:  "Does each have a description that is more than a to-do?",
        group: Group::Described,
        meets: Meets::Case(|facts, case, _| described(facts, &case.object.iri)),
    },
    Question {
        name:  "Use cases have an outcome",
        asks:  "Does each aim for an outcome, itself or in one of its stories?",
        group: Group::Described,
        meets: Meets::Case(|_, _, contents| !contents.outcomes.is_empty()),
    },
    Question {
        name:  "Use cases have a persona",
        asks:  "Does each involve a persona, itself or in one of its stories?",
        group: Group::Described,
        meets: Meets::Case(|_, _, contents| {
            contents
                .personas
                .values()
                .any(|stated| stated.by_case || !stated.stories.is_empty())
        }),
    },
    Question {
        name:  "Use cases have contents",
        asks:  "Does each have stories, or consist of smaller use cases?",
        group: Group::Described,
        meets: Meets::Case(|_, case, _| {
            !(case.stories.is_empty() && case.children.is_empty())
        }),
    },
    Question {
        name:  "Stories name a persona",
        asks:  "Does each say who it is for?",
        group: Group::Described,
        meets: Meets::Story(|facts, story| {
            facts.nodes(story, STORY_PERSONA).next().is_some()
        }),
    },
    Question {
        name:  "Stories contribute to an outcome",
        asks:  "Does each say what it helps achieve?",
        group: Group::Described,
        meets: Meets::Story(|facts, story| !outcomes(facts, story).is_empty()),
    },
    Question {
        name:  "Stories have a stereotype",
        asks:  "Does each say what kind of story it is?",
        group: Group::Described,
        meets: Meets::Story(|facts, story| {
            stereotype(facts, Kind::Story, story).is_some()
        }),
    },
    Question {
        name:  "Stories state how far they are",
        asks:  "Does each say in which state of its lifecycle it is?",
        group: Group::Described,
        meets: Meets::Story(|facts, story| {
            !current_states(facts, story).is_empty()
        }),
    },
    Question {
        name:  "Stories have an implementation",
        asks:  "Does each have a query or a workflow?",
        group: Group::Described,
        meets: Meets::LaterStory(implemented, [
            "has an implementation",
            "have an implementation",
        ]),
    },
    Question {
        name:  "Stories state their data elements",
        asks:  "Does each say what data it takes or returns?",
        group: Group::Described,
        meets: Meets::LaterStory(
            |facts, story| {
                [STORY_INPUT, STORY_OUTPUT].iter().any(|property| {
                    !elements(facts, story, property).is_empty()
                })
            },
            ["states its data elements", "state their data elements"],
        ),
    },
    Question {
        name:  "Stories have a scenario",
        asks:  "Does each have an example of what it returns or changes?",
        group: Group::Tested,
        meets: Meets::LaterStory(
            |facts, story| facts.nodes(story, HAS_SCENARIO).next().is_some(),
            ["has a scenario", "have a scenario"],
        ),
    },
];

/// The things that do not meet one question.
struct Missing<'a> {
    list:   List<'a>,
    /// How many there are in the part of each use case.
    // bounded: the use cases.
    totals: Vec<usize>,
}

/// The stories that something holds for, and how many are in each part.
type Stories<'a> = Missing<'a>;

/// The answers for all use cases of the website.
#[derive(Default)]
pub(super) struct Standing<'a> {
    // bounded: QUESTIONS.
    missing:  Vec<Missing<'a>>,
    stories:  Vec<usize>,
    later:    Vec<usize>,
    planning: Vec<usize>,
    /// How many stories meet each question that is asked later, due or not.
    // bounded: QUESTIONS.
    already: Vec<Vec<usize>>,
}

/// How one use case and everything beneath it stand.
pub(super) struct Tally {
    /// The use cases, this one included.
    pub(super) cases:    usize,
    pub(super) stories:  usize,
    /// Stories in the first phase of their lifecycle.
    pub(super) planning: usize,
    /// Stories of which nothing states whether they are past it.
    pub(super) unknown:  usize,
    /// What each of [`QUESTIONS`] found.
    pub(super) counts:   [Count; QUESTIONS.len()],
    /// How many stories meet each question that is asked later, due or not.
    already:             [usize; QUESTIONS.len()],
}

impl Tally {
    pub(super) fn group(&self, group: Group) -> Count {
        QUESTIONS
            .iter()
            .zip(self.counts)
            .filter(|(question, _)| question.group == group)
            .fold(Count::default(), |sum, (_, count)| sum + count)
    }

    /// What the stories already have for the question at `index`, when it is
    /// asked of none of them yet.
    pub(super) fn early(&self, index: usize) -> Option<Early> {
        let Meets::LaterStory(_, does) = QUESTIONS[index].meets else {
            return None;
        };
        (self.stories > 0 && self.counts[index].of == 0).then_some(Early {
            met: self.already[index],
            stories: self.stories,
            known: self.unknown == 0,
            does,
        })
    }

    /// The same for a group in which nothing is asked yet.
    pub(super) fn early_group(&self, group: Group) -> Option<Early> {
        (self.group(group).of == 0)
            .then(|| QUESTIONS.iter().position(|asked| asked.group == group))
            .flatten()
            .and_then(|index| self.early(index))
    }

    pub(super) fn score(&self) -> Score {
        Score::of([self.group(Group::Described), self.group(Group::Tested)])
    }
}

impl<'a> Missing<'a> {
    fn of<T: IntoIterator<Item = &'a NamedNode>>(
        order: &Order<'a>,
        things: impl Fn(&'a NamedNode) -> T,
    ) -> Self {
        let list = List::of(order, things);
        Self { totals: list.totals(order), list }
    }
}

impl<'a> Standing<'a> {
    pub(super) fn new(
        facts: &'a Facts,
        model: &'a Model,
        contents: &'a BTreeMap<NamedNode, Contents>,
        order: &Order<'a>,
    ) -> Self {
        let mut phases = Phases::default();
        // bounded: the stories.
        let progress: BTreeMap<&NamedNode, Progress> = model
            .stories
            .keys()
            .map(|story| (story, phases.progress(facts, story)))
            .collect();
        let is_later = |story: &NamedNode| {
            matches!(
                progress.get(story),
                Some(Progress::NoLifecycle | Progress::Later)
            )
        };
        let stories = |holds: &dyn Fn(&NamedNode) -> bool| -> Stories<'a> {
            Missing::of(order, |case| {
                model.cases[case]
                    .stories
                    .iter()
                    .filter(|story| holds(story))
                    .collect::<Vec<_>>() // bounded: the stories of one use case.
            })
        };
        Self {
            missing:  QUESTIONS
                .iter()
                .map(|question| {
                    match question.meets {
                        Meets::Case(meets) => {
                            Missing::of(order, |iri| {
                                (!meets(
                                    facts,
                                    &model.cases[iri],
                                    &contents[iri],
                                ))
                                .then_some(iri)
                            })
                        },
                        Meets::Story(meets) => {
                            stories(&|story| !meets(facts, story))
                        },
                        Meets::LaterStory(meets, _) => {
                            stories(&|story| {
                                is_later(story) && !meets(facts, story)
                            })
                        },
                    }
                })
                .collect(), // bounded: QUESTIONS.
            already:  QUESTIONS
                .iter()
                .map(|question| {
                    match question.meets {
                        Meets::LaterStory(meets, _) => {
                            stories(&|story| meets(facts, story)).totals
                        },
                        _ => Vec::new(),
                    }
                })
                .collect(), // bounded: QUESTIONS.
            stories:  stories(&|_| true).totals,
            later:    stories(&is_later).totals,
            planning: stories(&|story| {
                progress.get(story) == Some(&Progress::Planning)
            })
            .totals,
        }
    }

    /// The links that the lists of each use case need at most: what does not
    /// meet a question, its direct parts, and these and its stories once more
    /// where its surroundings are.
    pub(super) fn needs(&self, model: &Model, order: &Order<'_>) -> Vec<usize> {
        // bounded: the use cases, for each question and three more.
        order
            .cases()
            .iter()
            .enumerate()
            .flat_map(|(at, iri)| {
                let case = &model.cases[*iri];
                let parts = case.children.len();
                self.missing
                    .iter()
                    .map(move |missing| missing.totals[at].min(NAMED))
                    .chain(
                        [parts, parts, case.stories.len()].map(|n| n.min(MOST)),
                    )
            })
            .collect()
    }

    /// How the part of the tree at `part` stands.
    pub(super) fn tally(&self, part: &Range<usize>) -> Tally {
        let at = part.start;
        let (cases, stories) = (part.len(), self.stories[at]);
        let mut counts = [Count::default(); QUESTIONS.len()];
        for ((question, missing), count) in
            QUESTIONS.iter().zip(&self.missing).zip(&mut counts)
        {
            let of = match question.meets {
                Meets::Case(_) => cases,
                Meets::Story(_) => stories,
                Meets::LaterStory(..) => self.later[at],
            };
            *count = Count { met: of - missing.totals[at], of };
        }
        let mut already = [0; QUESTIONS.len()];
        for (totals, already) in self.already.iter().zip(&mut already) {
            *already = totals.get(at).copied().unwrap_or(0);
        }
        Tally {
            already,
            cases,
            stories,
            planning: self.planning[at],
            unknown: stories - self.later[at] - self.planning[at],
            counts,
        }
    }

    /// The first `most` things that do not meet the question at `question`.
    pub(super) fn missing(
        &self,
        question: usize,
        part: &Range<usize>,
        most: usize,
    ) -> Vec<&'a NamedNode> {
        self.missing[question].list.first(part, most)
    }
}
