//! The sentence made for a story that nobody told as one: "As a …, I want
//! to …, so that …".
use {
    super::{
        contents::outcomes,
        facts::Facts,
        site::{Site, link},
        text::cell,
        told::plain,
        vocabulary::STORY_PERSONA,
    },
    oxrdf::NamedNode,
};

/// Verbs that are nothing else at the start of a label.
const VERBS: &str =
    "accept access achieve acquire adapt add adjust admit adopt allocate \
     allow amend analyse analyze answer apply appoint approve arrange ask \
     assess assign attach authorise authorize avoid become begin book bring \
     browse build buy calculate cancel carry categorise categorize choose \
     classify collect combine communicate compare complain compute confirm \
     connect consolidate consult create decide declare define delegate delete \
     deliver derive describe detect determine disclose discover discuss \
     distinguish distribute divide download edit eliminate enable enforce \
     enrich enrol enroll ensure enter escalate establish evaluate examine \
     exchange exclude execute explain explore extend extract find follow \
     generate get give go grant guide handle have help hide identify \
     implement improve include inform inspect install integrate interpret \
     introduce invest investigate invite keep know learn leave let locate \
     lower maintain make manage meet merge minimise minimize modify move \
     navigate notify obtain observe onboard organise organize pay perform \
     pick predict prepare prevent prioritise prioritize prove provide publish \
     put raise reach read receive recognise recognize recommend reconcile \
     reduce refuse register reject remove rename renew replace reply request \
     resolve respond retrieve revoke route save say see select sell send set \
     settle share show simulate specify spot start stop store submit \
     subscribe suggest summarise summarize take tell terminate understand \
     unlock unite upload use validate verify visualise visualize weigh win \
     withdraw write";
/// Verbs that are often a noun or an adjective there, as in "Order history"
/// or "Clear ownership", unless one of [`OPENERS`] follows.
const DOUBTFUL: &str =
    "answer back balance block book call change charge check clean clear \
     close code comment complete contact control copy correct count cover \
     date debate design direct display document draft empty estimate exchange \
     export filter fix forecast forward free group import invoice issue label \
     link list load lock log map mark match measure model monitor name note \
     open order own pack plan preview price print process profile program \
     project protest query question quote rank rate record refund release \
     repair repeat report request reserve reset restrict restore return \
     review risk run sample scan schedule score screen search secure separate \
     share shortlist sign sort split state store structure supply support \
     swap switch target test time trace track trade train transfer transport \
     trigger turn update value view visit watch work";
/// Words that open what a verb is about, and never follow a noun.
const OPENERS: &str = "a all an another any both each every everything her \
                       his how its my no our several some that the their them \
                       these this those what when where whether which who \
                       whose why your";
/// Words that end as an abstract noun does, which takes no "a".
const UNCOUNTED: [&str; 9] = [
    "ance", "ence", "ment", "tion", "sion", "ing", "ness", "ship", "ics",
];
/// Words that open the part of a name that says more about its first part.
const JOINTS: [&str; 9] =
    ["of", "for", "in", "at", "with", "who", "on", "from", "to"];

fn among(words: &str, word: &str) -> bool {
    words.split_ascii_whitespace().any(|known| known == word)
}

/// The first word of `label` in lower case, without punctuation.
fn first_word(label: &str) -> String {
    label
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_end_matches([',', ':', ';'])
        .to_lowercase()
}

/// Whether `label` starts with a verb and says more than that.
fn is_action(label: &str) -> bool {
    let verb = first_word(label);
    let Some(next) = label.split_whitespace().nth(1).map(first_word) else {
        return false;
    };
    // A noun that is spelled as a verb is doubtful, whatever else it is.
    if among(DOUBTFUL, &verb) {
        among(OPENERS, &next) || verb == "search" && next == "for"
    } else {
        among(VERBS, &verb)
    }
}

/// Whether `word` is written as an acronym or a code is.
fn is_acronym(word: &str) -> bool {
    word.chars()
        .skip(1)
        .any(|c| c.is_uppercase() || c.is_ascii_digit())
}

/// `label` with a small first letter.
fn lowered(label: &str) -> String {
    let mut letters = label.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(letters).collect()
    })
}

/// The words of a label, without the full stop some have. Labels that are
/// questions or several sentences fit in no sentence.
fn phrase(label: &str) -> Option<&str> {
    let label = label.trim().trim_end_matches('.').trim_end();
    (!label.is_empty() &&
        !label.contains(['?', '!', '\n']) &&
        !label.contains(". "))
    .then_some(label)
}

/// What goes before the name of a persona, when that is known.
fn article(persona: &str) -> Option<&'static str> {
    let first = persona.split_whitespace().next()?;
    if matches!(
        first.to_lowercase().as_str(),
        "a" | "an" | "the" | "any" | "every" | "each"
    ) {
        return Some("");
    }
    let head = persona
        .split_whitespace()
        .take_while(|word| {
            !JOINTS.contains(&word.to_lowercase().as_str()) &&
                !word.starts_with('(')
        })
        .last()?
        .trim_end_matches(',')
        .to_lowercase();
    let plural = head.ends_with('s') &&
        !["ss", "us", "is"].iter().any(|end| head.ends_with(end)) ||
        matches!(head.as_str(), "people" | "staff" | "personnel");
    if plural || UNCOUNTED.iter().any(|end| head.ends_with(end)) {
        return None;
    }
    let lower = first.to_lowercase();
    let letter = first.chars().next()?;
    let vowel = if first.len() < 2 ||
        first
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(char::is_uppercase)
    {
        // Letters that are said one by one.
        "AEFHILMNORSX8".contains(letter)
    } else if ["uni", "use", "usa", "eu", "one", "ut"]
        .iter()
        .any(|start| lower.starts_with(start)) &&
        !["unin", "unim", "unid"]
            .iter()
            .any(|start| lower.starts_with(start))
    {
        false
    } else {
        ["hour", "honest", "heir", "honour", "honor"]
            .iter()
            .any(|start| lower.starts_with(start)) ||
            "aeiouAEIOU8".contains(letter)
    };
    Some(if vowel { "an " } else { "a " })
}

/// `items` joined as a sentence lists them.
fn listed(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} {word} {last}", first.join(", ")),
    }
}

/// The names of the things a story has of one kind, and the links to them.
struct Named {
    label: String,
    link:  String,
}

impl Named {
    /// Each of `things`, or `None` when one has no English name that fits.
    fn all<'a>(
        site: &Site<'_>,
        things: impl IntoIterator<Item = &'a NamedNode>,
        route: &str,
        spelled: impl Fn(&NamedNode, &str) -> String,
    ) -> Option<Vec<Self>> {
        things
            .into_iter()
            .map(|iri| {
                let label = phrase(site.facts.english_label(iri)?)?.to_owned();
                let text = spelled(iri, &label);
                let link = match site.object(iri) {
                    Some(object) => link(&text, route, &object.route),
                    None => cell(&text),
                };
                Some(Self { label, link: format!("**{link}**") })
            })
            .collect() // bounded: one story's facts.
    }
}

/// Whether the first word of `label` keeps its capital: it is an acronym, or
/// a name, which the other words or the descriptions of `iri` show.
fn keeps_capital(facts: &Facts, iri: &NamedNode, label: &str) -> bool {
    let mut words = label.split_whitespace();
    let Some(first) = words.next() else {
        return true
    };
    let mut others = words.filter(|word| word.len() > 3).peekable();
    let titled = others.peek().is_some() &&
        others.all(|word| word.starts_with(char::is_uppercase));
    is_acronym(first) ||
        titled ||
        facts.descriptions(iri).any(|text| {
            let words: Vec<&str> = text.split_whitespace().collect(); // bounded: one text.
            words.windows(2).any(|pair| {
                pair[0].ends_with(char::is_lowercase) &&
                    pair[1].trim_end_matches([',', '.', ';', ':']) == first
            })
        })
}

/// The sentence made of the label of `story`, its persona and its outcome,
/// as Markdown, or `None` when they do not surely make a right one.
pub(super) fn built(
    site: &Site<'_>,
    story: &NamedNode,
    route: &str,
) -> Option<String> {
    let facts = site.facts;
    let label = phrase(facts.english_label(story)?)?;
    if !is_action(label) || plain(label).contains("so that") {
        return None;
    }
    let personas = Named::all(
        site,
        facts.nodes(story, STORY_PERSONA),
        route,
        |_, label| label.to_owned(),
    )?;
    let personas: Vec<String> = personas
        .iter()
        .map(|persona| {
            Some(format!(
                "{}{}",
                article(&persona.label)?,
                persona.link
            ))
        })
        .collect::<Option<_>>()?; // bounded: one story's facts.
    let mut sentence = if personas.is_empty() {
        "I want to ".to_owned()
    } else {
        format!("As {}, I want to ", listed(&personas, "or"))
    };
    sentence.push_str(&cell(&lowered(label)));
    let aims = Named::all(
        site,
        outcomes(facts, story),
        route,
        |iri, label| {
            if is_action(label) || !keeps_capital(facts, iri, label) {
                lowered(label)
            } else {
                label.to_owned()
            }
        },
    )?;
    let (actions, results): (Vec<Named>, Vec<Named>) =
        aims.into_iter().partition(|aim| is_action(&aim.label));
    // A result that is a sentence itself cannot be achieved.
    if results.iter().any(|aim| {
        aim.label.split_whitespace().any(|word| {
            matches!(
                word,
                "is" | "are" |
                    "was" |
                    "were" |
                    "has" |
                    "have" |
                    "will" |
                    "can" |
                    "cannot" |
                    "must" |
                    "should" |
                    "does" |
                    "do"
            )
        }) || aim.label.starts_with("No ")
    }) {
        return None;
    }
    let links = |aims: &[Named]| {
        aims.iter().map(|aim| aim.link.clone()).collect::<Vec<_>>() // bounded: one story's facts.
    };
    let mut goals = links(&actions);
    if !results.is_empty() {
        goals.push(format!(
            "achieve {}",
            listed(&links(&results), "and")
        ));
    }
    if !goals.is_empty() {
        sentence.push_str(", so that I can ");
        sentence.push_str(&listed(&goals, "and"));
    }
    sentence.push('.');
    Some(sentence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_label_that_starts_with_a_verb_is_something_to_want() {
        for label in [
            "See a vessel in one view",
            "Find free berths",
            "Review the tides",
            "Search for a berth",
            "Create, move and remove berths",
            "Clear the quay",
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
            "Liegeplatz finden",
            "Finding a berth",
            "Reduced waiting time",
        ] {
            assert!(!is_action(label), "{label}");
        }
        assert_eq!(phrase("Which berths are free?"), None);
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
            ("US pilot", Some("a ")),
            ("User", Some("a ")),
            ("European pilot", Some("a ")),
            ("Unit head", Some("a ")),
            ("Uninsured skipper", Some("an ")),
            ("Hourly worker", Some("an ")),
            ("Head of operations", Some("a ")),
            ("The harbour board", Some("")),
            ("Business owner", Some("a ")),
            ("Stevedores", None),
            ("Sales", None),
            ("Management", None),
            ("Compliance", None),
        ] {
            assert_eq!(article(persona), expected, "{persona}");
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
