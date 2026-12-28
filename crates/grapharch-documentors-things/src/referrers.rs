//! What refers to a thing: the subjects whose statements name one of its
//! IRIs, by predicate.
use {
    super::{instance::SAME_AS, plan::ThingPages, thing::Thing},
    anyhow::Result,
    grapharch_core::{
        anonymous_order::AnonymousOrder,
        markdown_escape::escape,
        namespace::NAMESPACE,
        view::RevisionView,
    },
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet, HashSet},
};

/// Most subjects that are named for one predicate.
const MAX_NAMED: usize = 100;
/// Most blank nodes between a thing and the subjects that refer to it.
const MAX_ANONYMOUS: usize = 4096;
/// What GraphArch itself writes about a resource is no statement of a file.
const GENERATED: &str = "urn:grapharch:";

/// The subjects that refer to a thing with one predicate.
#[derive(Debug, Default)]
struct Referring {
    // bounded: MAX_NAMED.
    named: BTreeSet<NamedNode>,
    more:  usize,
}

/// Everything that refers to one thing.
#[derive(Debug, Default)]
pub(crate) struct Referrers(
    // bounded: the predicates of the sources.
    BTreeMap<NamedNode, Referring>,
);

impl Referrers {
    pub(crate) async fn read(
        view: &RevisionView,
        thing: &Thing,
    ) -> Result<Self> {
        let own: HashSet<&NamedNode> = thing.iris().collect(); // bounded: THING_NAMES.
        let mut referrers = Self::default();
        // A blank node stands for the subjects that refer to it.
        // bounded: THING_NAMES and MAX_ANONYMOUS.
        let mut open: Vec<NamedNode> = thing.iris().cloned().collect();
        let mut passed: HashSet<NamedNode> = HashSet::new(); // bounded: MAX_ANONYMOUS.
        while let Some(resource) = open.pop() {
            let mut rows = view
                .dataset()
                .select(format!(
                    "SELECT DISTINCT ?subject ?predicate WHERE {{ {} }} ORDER \
                     BY ?predicate ?subject",
                    view.pattern(&format!("?subject ?predicate {resource}"), 0)
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                let (Term::NamedNode(subject), Term::NamedNode(predicate)) =
                    (&row["subject"], &row["predicate"])
                else {
                    continue
                };
                if AnonymousOrder::is_anonymous(&row["subject"]) {
                    if passed.len() < MAX_ANONYMOUS &&
                        passed.insert(subject.clone())
                    {
                        open.push(subject.clone());
                    }
                } else if !subject.as_str().starts_with(GENERATED) &&
                    !predicate.as_str().starts_with(NAMESPACE) &&
                    !(predicate.as_str() == SAME_AS && own.contains(subject))
                {
                    referrers.add(predicate, subject);
                }
            }
        }
        Ok(referrers)
    }

    fn add(&mut self, predicate: &NamedNode, subject: &NamedNode) {
        let referring = self.0.entry(predicate.clone()).or_default();
        if referring.named.contains(subject) {
            return;
        }
        if referring.named.len() < MAX_NAMED {
            referring.named.insert(subject.clone());
        } else {
            referring.more += 1;
        }
    }

    /// A section that lists them, or nothing when there are none. `known`
    /// are the subjects that links lead to.
    pub(crate) fn markdown(
        &self,
        pages: &ThingPages,
        prefixes: &BTreeMap<String, String>,
        known: &HashSet<NamedNode>,
        marks: &str,
    ) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let compact =
            |iri: &NamedNode| AnnotatedTermDocumentor::compacted(prefixes, iri);
        let mut text = format!("\n\n{marks} Referred to by\n\n");
        for (predicate, referring) in &self.0 {
            let subjects: Vec<String> = referring
                .named
                .iter()
                .map(|subject| {
                    let name = match pages.place_of(subject) {
                        Some(place) => pages.things[place].title.clone(),
                        None => compact(subject),
                    };
                    if known.contains(subject) {
                        format!("[{}](<{}>)", escape(&name), subject.as_str())
                    } else {
                        escape(&name)
                    }
                })
                .collect(); // bounded: MAX_NAMED.
            text.push_str(&format!(
                "- `{}`: {}{}\n",
                compact(predicate),
                subjects.join(", "),
                match referring.more {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                }
            ));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::plan::tests::{harbour, iri},
        *,
    };

    #[test]
    fn subjects_are_named_by_predicate_and_the_rest_are_counted() {
        let mut referrers = Referrers::default();
        for ship in 0..MAX_NAMED + 3 {
            referrers.add(&iri("berth"), &iri(&format!("ship{ship:05}")));
        }
        referrers.add(&iri("berth"), &iri("ship00000"));
        referrers.add(&iri("owner"), &iri("elsewhere"));
        let known = HashSet::from([iri("ship00001")]);
        let prefixes = BTreeMap::from([(
            "https://harbour.example/".to_owned(),
            "h".to_owned(),
        )]);
        let text =
            referrers.markdown(&harbour(2, 100), &prefixes, &known, "##");
        assert!(text.contains(
            "## Referred to by\n\n- `h:berth`: https://harbour.example/ship"
        ));
        assert!(text.contains(
            "[https://harbour.example/ship00001]\
             (<https://harbour.example/ship00001>)"
        ));
        assert!(text.contains(" and 3 more\n- `h:owner`: h:elsewhere\n"));
        let none = Referrers::default();
        assert!(
            none.markdown(&harbour(2, 100), &prefixes, &known, "##")
                .is_empty()
        );
    }
}
