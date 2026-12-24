//! Which labels surely say what is so, such as "Vessels leave on time", and
//! can follow "so that" as they are. Every other label has another form.
use super::english::{
    ADDRESSES,
    DOUBTFUL,
    JOINTS,
    VERBS,
    among,
    bare,
    ends_in_s,
};

/// Words that are a subject by themselves.
const SUBJECTS: &str = "everybody everyone everything it nobody nothing \
                        somebody someone something they we";
/// Words that name several people without an ending that says so.
const GROUPS: &str = "children crew men people police staff women";
/// Words before a noun for several things.
const ALL: &str = "all few many most some";
/// Words after which the noun of a subject follows.
const BEFORE_ONE: &str = "each every no";
/// Words that make what follows them say more about a noun, or that open a
/// question or a condition.
const RELATIVE: &str = "although because how if so that unless until what \
                        when where whether which while who whom whose why";
/// Verbs that need something after them, whatever their subject is.
const LINKING: &str =
    "are cannot could do does gets had has have is must should was were would";
/// Verbs, not only nouns, when "it" or "they" does them.
const HAPPENING: &str = "arrive become depart go grow happen lose";
/// Verbs that name a thing too, as in "Price increases" or "Staff needs".
const ALSO_NOUNS: &str = "combine decrease fall find give include increase \
                          install keep leave make need remain rise run say \
                          sell stay stop take wait work";
/// Words that end in an "s" and say more about the noun after them, as in
/// "Sales increase".
const MODIFIERS: &str = "analytics business customs goods logistics news \
                         operations sales savings systems";

/// A verb in a label, as sure as its place makes it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verb {
    /// Nothing else than a verb.
    Sure,
    /// A verb after a subject that can have it, else a noun.
    AlsoNoun,
}

impl Verb {
    fn of(stem: &str) -> Option<Self> {
        if among(ALSO_NOUNS, stem) {
            Some(Self::AlsoNoun)
        } else {
            (among(VERBS, stem) || among(HAPPENING, stem)).then_some(Self::Sure)
        }
    }

    /// The verb that `word` is after one person or thing: "improves".
    fn of_one(word: &str) -> Option<Self> {
        let stem = word.strip_suffix('s')?;
        Self::of(stem)
            .or_else(|| Self::of(stem.strip_suffix('e')?))
            .or_else(|| Self::of(&format!("{}y", stem.strip_suffix("ie")?)))
    }
}

/// What a label may say.
pub(super) struct Clause<'a>(pub(super) &'a str);

impl Clause<'_> {
    /// Whether the label surely has a subject and what is said about it.
    pub(super) fn is_sure(&self) -> bool {
        if self.0.contains([',', '/', '&', '(']) {
            return false;
        }
        let words: Vec<String> = self.0.split_whitespace().map(bare).collect(); // bounded: one label.
        let Some(first) = words.first() else {
            return false;
        };
        if among(VERBS, first) ||
            among(LINKING, first) ||
            words.iter().any(|word| among(ADDRESSES, word))
        {
            return false;
        }
        let Some(at) = (1..words.len()).find(|at| Self::is_verb(&words, *at))
        else {
            return false;
        };
        // "Show customers are happy" starts with a verb of its own, and
        // "Control of berths improves" does not.
        !(among(DOUBTFUL, first) && at > 1 && !among(JOINTS, &words[1])) &&
            !words[..at].iter().any(|word| among(RELATIVE, word))
    }

    /// Whether the word at `at` surely is the verb of what is before it.
    fn is_verb(words: &[String], at: usize) -> bool {
        let (first, before, word) = (&words[0], &words[at - 1], &words[at]);
        // "In need", "of the work": a noun follows.
        if among(JOINTS, before) || among("a an and as or the", before) {
            return false;
        }
        if among(LINKING, word) {
            return at + 1 < words.len();
        }
        if at == 1 && among(SUBJECTS, first) {
            return Verb::of(word).is_some() || Verb::of_one(word).is_some();
        }
        if at > 1 && among(BEFORE_ONE, first) {
            return match Verb::of_one(word) {
                Some(Verb::Sure) => true,
                // "No price increases" is no statement, and "No vessel waits
                // for a berth" is one.
                Some(Verb::AlsoNoun) => {
                    first != "no" || matches!(word.as_str(), "waits" | "leaves")
                },
                None => false,
            };
        }
        let several = among(GROUPS, before) ||
            ends_in_s(before) && !among(MODIFIERS, before);
        if several && let Some(verb) = Verb::of(word) {
            // "Vessels leave", "Vessel operators reduce", "All vessels
            // leave". Further on, the subject may be one thing.
            return at == 1 ||
                at == 2 && (verb == Verb::Sure || among(ALL, first));
        }
        // "Safety improves", and "Control of berths improves".
        Verb::of_one(word) == Some(Verb::Sure) &&
            (!ends_in_s(before) ||
                words[..at].iter().any(|word| among(JOINTS, word)))
    }

    /// Whether the first word surely is no name, because only a noun for
    /// several things or a word for nobody in particular can be there.
    pub(super) fn is_common(&self) -> bool {
        let words: Vec<String> = self.0.split_whitespace().map(bare).collect(); // bounded: one label.
        matches!(words.as_slice(), [first, second, ..]
            if among(SUBJECTS, first) ||
                among(GROUPS, first) ||
                among(BEFORE_ONE, first) ||
                ends_in_s(first) && Verb::of(second).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_label_with_a_subject_and_a_verb_is_a_clause() {
        for label in [
            "Vessels leave on time",
            "Vessels need supervision",
            "Vessels are safe",
            "Every vessel gets a berth",
            "Each pilot knows the tides",
            "No vessel waits for a berth",
            "Nobody waits",
            "We know our customers",
            "Staff have rest",
            "Safety improves",
            "Compliance is guaranteed",
            "Order is restored",
            "Vessel supervision improves safety",
            "Control of berths improves",
            "Control of cargo improves",
            "All customers receive an answer",
        ] {
            assert!(Clause(label).is_sure(), "{label}");
        }
        for label in [
            "Quick departure",
            "Customers happy",
            "Better",
            "Sales increase",
            "Price increases",
            "No price increases",
            "No long delays",
            "Staff needs",
            "Compliance is",
            "Is safe",
            "Could do better",
            "As is process",
            "Berths that are free",
            "What is owed",
            "How it works",
            "Reduce what is owed",
            "Show customers are happy",
            "Your berth is free",
            "Vessels, crews and cargo leave safely",
            "Schnelle Abfahrt",
            "",
        ] {
            assert!(!Clause(label).is_sure(), "{label}");
        }
    }
}
