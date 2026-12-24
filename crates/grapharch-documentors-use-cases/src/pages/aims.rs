//! Whether a story says who wants it and which outcome it is for: one that
//! its use case, or a use case above that one, states.
use {
    super::{
        contents::outcomes,
        facts::Facts,
        issues::{Issues, Problem},
        model::Story,
        vocabulary::{
            HAS_OUTCOME,
            OUTCOME_TARGET,
            OUTCOME_USE_CASE,
            STORY_PART_OF,
            STORY_PERSONA,
            UC_PART_OF,
            USE_CASE,
        },
    },
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

/// The outcomes that the use cases of a story, and all those above them,
/// state.
struct Reachable<'a>(BTreeSet<&'a NamedNode>); // bounded: the outcomes above one story.

impl<'a> Reachable<'a> {
    /// `None` when no collected file describes one of these use cases, or
    /// the story has none: what they state is not known then.
    fn of(facts: &'a Facts, story: &NamedNode) -> Option<Self> {
        let mut stated = BTreeSet::new(); // bounded: the outcomes above one story.
        let mut seen: BTreeSet<&NamedNode> = BTreeSet::new(); // bounded: the use cases above one story.
        let mut open: Vec<&NamedNode> =
            facts.nodes(story, STORY_PART_OF).collect(); // bounded: the use cases above one story.
        if open.is_empty() || facts.full {
            return None;
        }
        while let Some(case) = open.pop() {
            // A use case with several parents has all of them, and a cycle
            // ends where it began.
            if !seen.insert(case) {
                continue;
            }
            if !facts.is_a(case, USE_CASE) {
                return None;
            }
            stated.extend(facts.nodes(case, HAS_OUTCOME));
            stated.extend(
                facts
                    .naming(OUTCOME_USE_CASE, case)
                    .iter()
                    .flat_map(|link| facts.nodes(link, OUTCOME_TARGET)),
            );
            open.extend(facts.nodes(case, UC_PART_OF));
        }
        Some(Self(stated))
    }
}

impl Story {
    /// Report what the sentence of the story lacks, and each outcome that is
    /// not one of its use case or of a use case above it.
    pub(super) fn check_aims(&self, facts: &Facts, issues: &mut Issues) {
        let (iri, title) = (&self.object.iri, &self.object.title);
        if facts.nodes(iri, STORY_PERSONA).next().is_none() {
            issues.add(
                Problem::StoryNoPersona,
                iri,
                format!("story {title:?} names no persona"),
            );
        }
        let aims = outcomes(facts, iri);
        if aims.is_empty() {
            issues.add(
                Problem::StoryNoOutcome,
                iri,
                format!("story {title:?} names no outcome"),
            );
            return;
        }
        let Some(reachable) = Reachable::of(facts, iri) else {
            return;
        };
        for aim in aims {
            if !reachable.0.contains(aim) {
                issues.add(
                    Problem::StoryUnrelatedOutcome,
                    iri,
                    format!(
                        "story {title:?} contributes to {:?}, which neither \
                         its use case nor a use case above it states",
                        facts.title(aim)
                    ),
                );
            }
        }
    }
}
