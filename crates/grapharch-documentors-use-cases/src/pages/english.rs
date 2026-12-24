//! Which English labels surely fit in the sentence made for a story. Each
//! rule answers "no" when it is not sure: the sentence then has a form that
//! is right for any label.

use super::{long::Long, ordinary::without_stop};

/// Verbs that are nothing else at the start of a label.
pub(super) const VERBS: &str =
    "accept achieve acquire adapt add adjust admit adopt allocate allow amend \
     analyse analyze apply appoint approve arrange ask assess assign attach \
     authorise authorize avoid become begin bring calculate carry categorise \
     categorize choose classify collect combine communicate compare complain \
     compute confirm connect consolidate consult create decide declare define \
     delete deliver derive describe detect determine disclose discover \
     discuss distinguish distribute divide eliminate enable enforce enrich \
     enrol enroll ensure enter escalate establish evaluate examine exclude \
     execute explain explore extend find follow generate get give have hide \
     identify implement improve include inform inspect install integrate \
     interpret introduce invest investigate keep know learn let locate \
     maintain make manage minimise minimize modify navigate notify obtain \
     observe organise organize perform predict prepare prevent prioritise \
     prioritize prove provide publish receive recognise recognize recommend \
     reconcile reduce remove rename renew replace resolve respond retrieve \
     revoke say see sell send settle simulate specify submit subscribe \
     suggest summarise summarize tell terminate understand unlock unite \
     validate verify visualise visualize weigh withdraw write";
/// Verbs that are also a noun or an adjective, as in "Order history" or
/// "Start date", so that only one of [`OPENERS`] makes them certain.
pub(super) const DOUBTFUL: &str =
    "access answer back balance block book browse build buy call cancel \
     change charge check clean clear close code comment complete contact \
     control copy correct count cover date debate delegate design direct \
     display document download draft edit empty estimate exchange export \
     extract filter fix forecast forward free go grant group guide handle \
     help import invite invoice issue label leave link list load lock log \
     lower map mark match measure meet merge model monitor move name note \
     onboard open order own pack pay pick plan preview price print process \
     profile program project protest put query question quote raise rank rate \
     reach read record refund refuse register reject release repair repeat \
     reply report request reserve reset restrict restore return review risk \
     route run sample save scan schedule score screen search secure select \
     separate set share shortlist show sign sort split spot start state stop \
     store structure supply support swap switch take target test time trace \
     track trade train transfer transport trigger turn update upload use \
     value view visit watch win work";
/// Words that open what a verb is about, and do not follow a noun.
pub(super) const OPENERS: &str = "a all an another any both each every \
                                  everything her his how its my our several \
                                  the their them these this those what whether";
/// Words by which a label addresses the system, not the persona.
pub(super) const ADDRESSES: &str = "me us you your yours yourself";
/// Words that open the part of a name that says more about its first part.
pub(super) const JOINTS: &str = "of for in at with who on from to by across \
                                 within between over during under through";

/// Names of roles that no ending in [`Persona::ENDINGS`] tells.
pub(super) const ROLES: &str =
    "actuary agent apprentice architect associate attorney authority bank \
     board boss captain chair chef chief child citizen clerk client coach \
     colleague committee company cook department executive expert guard guest \
     guide head host individual intern judge lead master member minister \
     notary nurse official operative parent partner patient person pilot \
     president professional regulator representative resident scientist \
     secretary specialist sponsor steward student superintendent team user \
     vendor vice-president";
/// Words with such an ending that are no role.
const NO_ROLES: &str = "computer exterior former gender inner interior junior \
                        labor list lower major minor number other outer paper \
                        power prior senior upper water weather";
/// Names of people that a role never starts with.
pub(super) const PEOPLE: &str =
    "adam alan alex alexander alice amy andrew ann anna anne anthony barbara \
     ben brian carol charles chris christopher claire daniel david deborah \
     diana donald dorothy edward elizabeth emily emma eric fatima frank \
     george hans helen henry jack jacob james jane jason jennifer jessica jim \
     joe john jose joseph julia karen kate keith kevin laura linda lisa louis \
     lucy margaret maria mark martin mary matthew michael michelle mike \
     mohamed mohammed nancy nicholas olivia pamela patricia paul peter philip \
     rachel ralph rebecca richard robert roger ruth sam samuel sandra sara \
     sarah simon sofia sophie stephen steven susan thomas tim tom victoria \
     walter william";

/// Words that make a label a statement, which nobody can achieve.
pub(super) const STATEMENTS: &str =
    "am are be been can cannot could did do does everybody everyone few gets \
     had has have is many may might must nobody none nothing no not shall \
     should somebody someone they was we were will would every each all \
     people staff children men women crew police that which who when";

/// Words that make a name of the verb before them, as in "Submit button".
const NAMING: &str = "button dialog icon menu";
/// Names that start with a verb, by their first two words.
const NAMES: &str = "attach-rate carry-trade get-well install-base sell-side";

pub(super) fn among(words: &str, word: &str) -> bool {
    words.split_ascii_whitespace().any(|known| known == word)
}

/// A word in lower case, without the punctuation around it.
pub(super) fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// Whether all letters of `word` are capitals, and it has several.
pub(super) fn is_capitals(word: &str) -> bool {
    let mut letters = word.chars().filter(|c| c.is_alphabetic()).peekable();
    letters.peek().is_some() &&
        word.chars().filter(|c| c.is_alphabetic()).count() > 1 &&
        letters.all(char::is_uppercase)
}

/// Whether `word` ends as the plural of a noun does, or a verb after "it".
pub(super) fn ends_in_s(word: &str) -> bool {
    word.len() > 3 &&
        word.ends_with('s') &&
        !["ss", "us", "is"].iter().any(|end| word.ends_with(end))
}

/// The words of a label, without the full stop some have. A question,
/// several sentences, markup or a very long text fit in no sentence.
pub(super) fn phrase(label: &str) -> Option<&str> {
    let label = without_stop(label.trim());
    (!label.is_empty() &&
        !label.ends_with("..") &&
        !Long(label).is_too_long() &&
        !label.contains([
            '?', '!', '\n', ';', '<', '>', '[', ']', '{', '}', '*', '`', '|',
        ]) &&
        ![". ", ": ", " - ", " – ", " — "]
            .iter()
            .any(|end| label.contains(end)))
    .then_some(label)
}

/// `label` with a small first letter.
pub(super) fn lowered(label: &str) -> String {
    let mut letters = label.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(letters).collect()
    })
}

/// `items` joined as a sentence lists them.
pub(super) fn listed(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} {word} {last}", first.join(", ")),
    }
}

/// Whether `label` can follow "I want to": it surely starts with a verb,
/// and says more than that.
pub(super) fn is_action(label: &str) -> bool {
    let words: Vec<String> = label.split_whitespace().map(bare).collect(); // bounded: one label.
    let [verb, next, ..] = words.as_slice() else {
        return false;
    };
    if label.split_whitespace().next().is_some_and(is_capitals) ||
        words.iter().any(|word| among(ADDRESSES, word)) ||
        label.contains("so that")
    {
        return false;
    }
    // "Know how to dock", but not "Know how transfer".
    if among(NAMING, next) ||
        among(NAMES, &format!("{verb}-{next}")) ||
        verb == "know" &&
            next == "how" &&
            words.get(2).is_none_or(|third| third != "to")
    {
        return false;
    }
    if among(DOUBTFUL, verb) {
        among(OPENERS, next) || verb == "search" && next == "for"
    } else {
        among(VERBS, verb)
    }
}

/// The name of a persona.
pub(super) struct Persona<'a>(pub(super) &'a str);

impl Persona<'_> {
    /// Endings of the names of roles.
    const ENDINGS: [&'static str; 11] = [
        "er", "or", "ist", "yst", "ant", "ian", "eer", "ee", "man", "woman",
        "person",
    ];

    /// "a " or "an ", when the name can surely follow it and it is known
    /// which is said.
    pub(super) fn article(&self) -> Option<&'static str> {
        self.is_role().then(|| self.sound()).flatten()
    }

    /// Whether the name is that of one role.
    fn is_role(&self) -> bool {
        let words: Vec<String> = self
            .0
            .split_whitespace()
            .take_while(|word| !word.starts_with('('))
            .map(str::to_lowercase)
            .collect(); // bounded: one label.
        if words.iter().any(|word| {
            word.contains(['/', ',', '&', '+']) ||
                matches!(word.as_str(), "and" | "or")
        }) || words.first().is_none_or(|word| {
            among(PEOPLE, word) ||
                among(OPENERS, word) ||
                among(STATEMENTS, word)
        }) {
            return false;
        }
        let Some(head) =
            words.iter().take_while(|word| !among(JOINTS, word)).last()
        else {
            return false;
        };
        let last = head.rsplit('-').next().unwrap_or(head);
        among(ROLES, last) ||
            last.len() > 3 &&
                !among(NO_ROLES, last) &&
                Self::ENDINGS.iter().any(|end| last.ends_with(end))
    }

    /// The article that is said before the first word.
    fn sound(&self) -> Option<&'static str> {
        const LETTERS: &str = "AEFHILMNORSX";
        let first = self
            .0
            .split(|c: char| c.is_whitespace() || c == '-')
            .next()?;
        let said = |vowel| if vowel { "an " } else { "a " };
        let letter = first.chars().next()?;
        if letter.is_ascii_digit() {
            // "An 8", "a 3"; 11 and 18 are "an" and 12 is "a".
            return (letter != '1').then(|| said(letter == '8'));
        }
        let spelled = said(LETTERS.contains(letter.to_ascii_uppercase()));
        let capitals = first.chars().take_while(|c| c.is_uppercase()).count();
        let letters = first.chars().filter(|c| c.is_alphabetic()).count();
        if letters == 1 {
            return Some(spelled);
        }
        let read = said(Self::opens_with_vowel(&first.to_lowercase()));
        if capitals < 2 {
            return Some(read);
        }
        // Letters are said one by one when nobody can read them as a word.
        let unreadable = letters == 2 ||
            !first
                .to_lowercase()
                .contains(['a', 'e', 'i', 'o', 'u', 'y']);
        (unreadable || spelled == read).then_some(spelled)
    }

    /// Whether a word in lower case is said with a vowel first.
    fn opens_with_vowel(word: &str) -> bool {
        let opens = |starts: &[&str]| {
            starts.iter().any(|start| word.starts_with(start))
        };
        if opens(&["hour", "honest", "heir", "honour", "honor"]) {
            return true;
        }
        // Said as "you" or "one".
        let consonant = opens(&[
            "eu", "one", "once", "uni", "ura", "uru", "use", "usa", "usu",
            "util", "uk", "ubi",
        ]) && !opens(&["unin", "unim", "unid"]);
        !consonant && word.starts_with(['a', 'e', 'i', 'o', 'u'])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_label_that_surely_starts_with_a_verb_is_something_to_want() {
        for label in [
            "See a vessel in one view",
            "Find free berths",
            "Review the tides",
            "Search for a berth",
            "Create, move and remove berths",
            "Clear the quay",
            "Start the engine",
            "Show all berths",
            "Know how to dock",
            "Find trade between related parties",
            "Calculate rate changes",
        ] {
            assert!(is_action(label), "{label}");
        }
        for label in [
            "Find",
            "Vessel overview",
            "Order history",
            "Review status",
            "Search results",
            "Clear ownership",
            "Record that counts",
            "Time when a vessel arrives",
            "Liegeplatz finden",
            "Finding a berth",
            "Reduced waiting time",
            "Show me the free berths",
            "Find your berth",
            "FIND FREE BERTHS",
            "Start een schip",
            "Sell side analysis",
            "Know how transfer",
            "Submit button",
            "Install base overview",
            "Carry trade overview",
        ] {
            assert!(!is_action(label), "{label}");
        }
        for label in [
            "Which berths are free?",
            "Find <b>free</b> berths",
            "Find `berths`",
            "Find berths vs. moorings",
            "Find berths: phase 2",
        ] {
            assert_eq!(phrase(label), None);
        }
        assert_eq!(phrase("Find a berth."), Some("Find a berth"));
    }

    #[test]
    fn a_persona_has_the_article_that_is_said() {
        for (persona, expected) in [
            ("Harbour master", Some("a ")),
            ("Officer", Some("an ")),
            ("KYC analyst", Some("a ")),
            ("AML investigator", Some("an ")),
            ("HR manager", Some("an ")),
            ("HGV driver", Some("an ")),
            ("US pilot", Some("a ")),
            ("UN officer", Some("a ")),
            ("IT manager", Some("an ")),
            ("CFO assistant", Some("a ")),
            ("MSc student", Some("an ")),
            ("PhD student", Some("a ")),
            ("X-ray technician", Some("an ")),
            ("E-commerce manager", Some("an ")),
            ("B2B seller", Some("a ")),
            ("3D artist", Some("a ")),
            ("DevOps engineer", Some("a ")),
            ("User", Some("a ")),
            ("European pilot", Some("a ")),
            ("Ukrainian pilot", Some("a ")),
            ("Unit head", Some("a ")),
            ("Uninsured skipper", Some("an ")),
            ("Hourly worker", Some("an ")),
            ("Head of operations", Some("a ")),
            ("Co-owner", Some("a ")),
            ("Business owner", Some("a ")),
            ("Customer (retail)", Some("a ")),
            ("18-year-old driver", None),
            ("SWIFT operator", None),
            ("SOX auditor", None),
            ("NATO officer", None),
            ("SEPA clerk", None),
            ("UNESCO officer", None),
            ("The harbour board", None),
            ("Every pilot", None),
            ("Everyone", None),
            ("Pilot and master", None),
            ("Customer / supplier", None),
            ("Stevedores", None),
            ("Children", None),
            ("Police", None),
            ("Legal", None),
            ("Sales", None),
            ("Management", None),
            ("Compliance", None),
            ("Senior", None),
            ("John Smith", None),
            ("Peter Baker", None),
        ] {
            assert_eq!(Persona(persona).article(), expected, "{persona}");
        }
    }

    #[test]
    fn a_list_ends_with_its_word() {
        let items = ["a", "b", "c"].map(str::to_owned);
        assert_eq!(listed(&items[..1], "or"), "a");
        assert_eq!(listed(&items[..2], "or"), "a or b");
        assert_eq!(listed(&items, "and"), "a, b and c");
    }
}
