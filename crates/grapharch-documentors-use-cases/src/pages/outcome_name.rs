//! How a sentence can name an outcome: as something to do, as something to
//! achieve, as what is then so, or by its name alone.
use super::{
    clause::Clause,
    english::{
        DOUBTFUL,
        JOINTS,
        STATEMENTS,
        VERBS,
        among,
        bare,
        ends_in_s,
        is_action,
        lowered,
        phrase,
    },
};

/// Things to achieve that no ending in [`Outcome::ENDINGS`] tells.
const RESULTS: &str =
    "access accountability accuracy adoption alignment availability awareness \
     business capacity care clarity collaboration completeness compliance \
     consistency control cooperation cost costs coverage culture data \
     decisions departure efficiency experience exposure flexibility freedom \
     funding growth health improvement income insight insights \
     interoperability knowledge learning loyalty margin margins occupancy \
     onboarding outcome outcomes overview performance planning pricing \
     privacy productivity profit profits progress quality reporting \
     reputation resilience results retention revenue safety savings security \
     service speed stability success sustainability throughput time \
     traceability training transparency trust understanding use value view \
     visibility advantage decision-making gains response trail";
/// Other verbs that say what something does.
const DOING: &str = "arrive become decrease depart fall go grow happen \
                     increase leave lose need remain rise run stay stop take \
                     wait work";
/// Words that are never a name, with which the name of an outcome starts.
const COMMON: &str =
    "a an the accurate active actual additional adequate affordable automated \
     automatic basic best better broad business central certain cheap clean \
     clear clearer close coherent common competitive complete compliant \
     consistent continuous correct cost customer data deep detailed digital \
     direct early earlier easier easy economic effective efficient enhanced \
     external fair fairer fast faster fewer financial flexible free full \
     fuller good great greater happy healthy high higher holistic honest \
     immediate improved increased informed integrated internal large larger \
     lean less local long longer low lower market maximum measurable minimal \
     modern more national new objective one open operational optimal \
     optimised optimized organisational organizational overall personal \
     positive predictable proactive product proper public quick quicker quiet \
     rapid real real-time reduced regular regulatory reliable responsible \
     rich risk robust safe safer secure shared short shorter simple simpler \
     single smart smooth social stable staff steady strategic strong stronger \
     sustainable team technical timely total transparent trusted unified \
     uniform user valid well wide wider agile audit competitor cross crime \
     document employee energy environmental finance fraud fuel growth \
     identity information legal management money network payment people \
     process project quality regulator reputational resource revenue sales \
     service software supplier supply vendor vessel waste work";

/// An English label of an outcome, without a full stop.
struct Outcome<'a>(&'a str);

impl Outcome<'_> {
    /// Endings of nouns that name a state or a process.
    const ENDINGS: [&'static str; 10] = [
        "tion", "sion", "ment", "ance", "ence", "ancy", "ency", "ity", "ness",
        "ship",
    ];

    /// Whether the name can follow "achieve": it is surely a noun, with what
    /// says more about it, and no statement.
    fn is_result(&self) -> bool {
        if self.0.contains([',', '/', '&', '(']) {
            return false;
        }
        let words: Vec<String> = self.0.split_whitespace().map(bare).collect(); // bounded: one label.
        let ends =
            |word: &str| among(JOINTS, word) || matches!(word, "and" | "or");
        let statement = words.iter().enumerate().any(|(index, word)| {
            let stem = word
                .strip_suffix("es")
                .filter(|stem| among(VERBS, stem) || among(DOING, stem))
                .or_else(|| word.strip_suffix('s'))
                .unwrap_or(word);
            among(STATEMENTS, word) ||
                among(VERBS, stem) ||
                among(DOING, stem) ||
                // "Vessels need …", "Supervision improves …".
                ends_in_s(word) &&
                    words.get(index + 1).is_some_and(|next| !ends(next))
        });
        let head = words.iter().take_while(|word| !ends(word)).last();
        !statement &&
            head.is_some_and(|head| {
                among(RESULTS, head) ||
                    Self::ENDINGS.iter().any(|end| {
                        head.len() > end.len() + 2 && head.ends_with(end)
                    })
            })
    }

    /// Whether the first word is surely no name, so that it has a small
    /// first letter in a sentence.
    fn is_common(&self) -> bool {
        let mut words = self.0.split_whitespace();
        let Some(first) = words.next() else {
            return false;
        };
        // An acronym or a code, or a name whose words all have a capital.
        let mut others = words.filter(|word| word.len() > 3).peekable();
        let titled = others.peek().is_some() &&
            others.all(|word| word.starts_with(char::is_uppercase));
        let coded = first
            .chars()
            .skip(1)
            .any(|c| c.is_uppercase() || c.is_ascii_digit());
        if titled || coded {
            return false;
        }
        let word = bare(first.split('-').next().unwrap_or(first));
        [COMMON, VERBS, DOUBTFUL, RESULTS]
            .iter()
            .any(|words| among(words, &word)) ||
            word.ends_with("tion") ||
            Clause(self.0).is_common()
    }
}

/// How a sentence says what an outcome is to a story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wording {
    /// "so that I can reduce the fuel used".
    Do,
    /// "so that I can achieve quick departure".
    Achieve,
    /// "so that vessels leave on time".
    Clause,
    /// "so that it contributes to Better": right for any label.
    Name,
}

/// What an outcome is called.
pub(super) struct OutcomeName<'a> {
    title:   &'a str,
    /// Its label, when that may be English.
    english: Option<&'a str>,
}

impl<'a> OutcomeName<'a> {
    pub(super) fn new(title: &'a str, english: Option<&'a str>) -> Self {
        Self { title, english }
    }

    /// The form of the sentence that is right for the name, and the name as
    /// it is spelled there.
    pub(super) fn worded(&self) -> (Wording, String) {
        let Some(label) = self.english.and_then(phrase) else {
            return (Wording::Name, self.title.to_owned());
        };
        if is_action(label) {
            return (Wording::Do, lowered(label));
        }
        let outcome = Outcome(label);
        let wording = if outcome.is_result() {
            Wording::Achieve
        } else if Clause(label).is_sure() {
            Wording::Clause
        } else {
            return (Wording::Name, self.title.to_owned());
        };
        let text = if outcome.is_common() {
            lowered(label)
        } else {
            label.to_owned()
        };
        (wording, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_noun_is_something_to_achieve() {
        for outcome in [
            "Quick departure",
            "Basel III compliance",
            "Rotterdam throughput growth",
            "Access control",
            "100% occupancy",
            "Reduced costs",
            "Reduction of costs in port",
            "Safety and compliance",
            "A better overview",
        ] {
            assert!(Outcome(outcome).is_result(), "{outcome}");
        }
        for outcome in [
            "Vessels leave on time",
            "Every vessel gets a berth",
            "No vessel waits for a berth",
            "Nobody waits",
            "Customers happy",
            "Better",
            "Vessels need supervision",
            "Vessel supervision improves safety",
            "Control of berths improves",
            "Control of cargo improves",
            "Vessels, crews and cargo leave safely",
            "Compliance is guaranteed",
            "Crew reduce exposure",
        ] {
            assert!(!Outcome(outcome).is_result(), "{outcome}");
        }
    }

    #[test]
    fn a_first_word_that_may_be_a_name_keeps_its_capital() {
        for outcome in
            ["Quick departure", "Access control", "Reduction of cost"]
        {
            assert!(Outcome(outcome).is_common(), "{outcome}");
        }
        for outcome in [
            "Basel III compliance",
            "Rotterdam throughput growth",
            "KYC compliance",
            "Quick Berth Departure",
        ] {
            assert!(!Outcome(outcome).is_common(), "{outcome}");
        }
    }

    #[test]
    fn every_label_has_a_form_that_is_right_for_it() {
        use Wording::{Achieve, Clause, Do, Name};
        for (label, wording, text) in [
            ("Quick departure", Achieve, "quick departure"),
            ("Fraud prevention.", Achieve, "fraud prevention"),
            (
                "Cross-silo insights",
                Achieve,
                "cross-silo insights",
            ),
            (
                "Enhanced decision-making",
                Achieve,
                "enhanced decision-making",
            ),
            (
                "Basel III compliance",
                Achieve,
                "Basel III compliance",
            ),
            ("Customer Trust", Achieve, "Customer Trust"),
            ("Reduce the fuel used", Do, "reduce the fuel used"),
            (
                "Vessels leave on time",
                Clause,
                "vessels leave on time",
            ),
            ("Nobody waits", Clause, "nobody waits"),
            (
                "Siemens is certified",
                Clause,
                "Siemens is certified",
            ),
            ("Better", Name, "Better"),
            ("Show me the berths", Name, "Show me the berths"),
            ("Are we safe?", Name, "Are we safe?"),
            ("Phase 2: berths", Name, "Phase 2: berths"),
            ("Customers happy", Name, "Customers happy"),
        ] {
            assert_eq!(
                OutcomeName::new(label, Some(label)).worded(),
                (wording, text.to_owned()),
                "{label}"
            );
        }
        // A label in another language is only a name.
        assert_eq!(
            OutcomeName::new("Quick departure", None).worded(),
            (Name, "Quick departure".to_owned())
        );
    }
}
