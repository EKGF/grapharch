//! Everything the use case pages read, loaded once from a pinned revision.
use {
    super::{
        text::first_words,
        vocabulary::{
            BUSINESS_TERM,
            CLASSES,
            DESCRIPTIONS,
            LABELS,
            MANIFESTATION,
            PREFERRED_MANIFESTATION,
            PROPERTIES,
            QUERY_TEXT,
            RDF_TYPE,
            SLUG,
            SUBTITLE,
        },
    },
    anyhow::{Result, bail},
    grapharch_core::{MARKDOWN_DESCRIPTION, view::RevisionView},
    oxrdf::{Literal, NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

/// Most statements about use cases one website documents.
pub(super) const MAX_FACTS: usize = 1_000_000;
/// Resources whose texts one query reads.
const BATCH: usize = 256;
/// Deepest anonymous value that is compared by its content.
const MAX_DEPTH: usize = 16;

type Properties = BTreeMap<String, Vec<Term>>;

/// The statements the pages are written from, by subject and by object.
#[derive(Default)]
pub(super) struct Facts {
    // bounded: MAX_FACTS statements in both directions.
    subjects:        BTreeMap<NamedNode, Properties>,
    inverse:         BTreeMap<NamedNode, BTreeMap<String, Vec<NamedNode>>>,
    /// The implementations that state their query text.
    queries:         BTreeSet<NamedNode>,
    count:           usize,
    /// Whether statements beyond [`MAX_FACTS`] were left out.
    pub(super) full: bool,
}

impl Facts {
    pub(super) async fn read(view: &RevisionView) -> Result<Self> {
        let mut facts = Self::default();
        let list = |values: &[&str]| {
            values
                .iter()
                .map(|value| format!("<{value}>"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        // What there is comes first: there may be no room for everything.
        facts
            .load(
                view,
                &format!(
                    "VALUES ?o {{ {} }} BIND(<{RDF_TYPE}> AS ?p)",
                    list(&CLASSES)
                ),
                &format!("?s <{RDF_TYPE}> ?o"),
            )
            .await?;
        facts
            .load(
                view,
                &format!("VALUES ?p {{ {} }}", list(PROPERTIES)),
                "?s ?p ?o",
            )
            .await?;
        let mut named: BTreeSet<NamedNode> =
            facts.subjects.keys().cloned().collect(); // bounded: MAX_FACTS.
        named.extend(facts.inverse.keys().cloned());
        let texts = list(
            &LABELS
                .iter()
                .chain(&DESCRIPTIONS)
                .chain([&SUBTITLE, &MARKDOWN_DESCRIPTION])
                .copied()
                .collect::<Vec<_>>(),
        );
        for batch in named.into_iter().collect::<Vec<_>>().chunks(BATCH) {
            let subjects = batch
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            facts
                .load(
                    view,
                    &format!(
                        "VALUES ?s {{ {subjects} }} VALUES ?p {{ {texts} }}"
                    ),
                    "?s ?p ?o",
                )
                .await?;
        }
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s WHERE {{ {} }}",
                view.pattern(&format!("?s <{QUERY_TEXT}> ?text"), 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(implementation) = &row["s"] {
                facts.queries.insert(implementation.clone());
            }
        }
        facts.sort();
        Ok(facts)
    }

    async fn load(
        &mut self,
        view: &RevisionView,
        bindings: &str,
        pattern: &str,
    ) -> Result<()> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s ?p ?o WHERE {{ {bindings} {} }}",
                view.pattern(pattern, 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(subject), Term::NamedNode(predicate)) =
                (&row["s"], &row["p"])
            else {
                bail!("use case facts must have IRI subjects")
            };
            if self.count == MAX_FACTS {
                self.full = true;
                break;
            }
            self.count += 1;
            let object = row["o"].clone();
            if let Term::NamedNode(object) = &object {
                self.inverse
                    .entry(object.clone())
                    .or_default()
                    .entry(predicate.as_str().to_owned())
                    .or_default()
                    .push(subject.clone());
            }
            self.subjects
                .entry(subject.clone())
                .or_default()
                .entry(predicate.as_str().to_owned())
                .or_default()
                .push(object);
        }
        Ok(())
    }

    /// Order every list by value; an anonymous value by what it states,
    /// never by its identity, so pages are the same in every build.
    fn sort(&mut self) {
        let mut keys: BTreeMap<NamedNode, String> = BTreeMap::new(); // bounded: MAX_FACTS.
        for subject in self.subjects.keys().filter(|node| anonymous(node)) {
            keys.insert(subject.clone(), self.canonical(subject, 0));
        }
        let key = |term: &Term| {
            match term {
                Term::NamedNode(node) => {
                    keys.get(node)
                        .cloned()
                        .unwrap_or_else(|| node.as_str().to_owned())
                },
                other => other.to_string(),
            }
        };
        for values in self.subjects.values_mut().flat_map(BTreeMap::values_mut)
        {
            values.sort_by_cached_key(&key);
        }
        for values in self.inverse.values_mut().flat_map(BTreeMap::values_mut) {
            values.sort();
        }
    }

    /// What identifies `node` in every build: its IRI, or what a blank node
    /// says.
    pub(super) fn identity(&self, node: &NamedNode) -> String {
        if anonymous(node) {
            self.canonical(node, 0)
        } else {
            node.as_str().to_owned()
        }
    }

    fn canonical(&self, node: &NamedNode, depth: usize) -> String {
        let Some(properties) =
            self.subjects.get(node).filter(|_| depth < MAX_DEPTH)
        else {
            return String::new();
        };
        let mut parts: Vec<String> = properties
            .iter()
            .flat_map(|(predicate, values)| {
                values.iter().map(move |value| {
                    match value {
                        Term::NamedNode(value) if anonymous(value) => {
                            format!(
                                "{predicate}({})",
                                self.canonical(value, depth + 1)
                            )
                        },
                        value => format!("{predicate}{value}"),
                    }
                })
            })
            .collect(); // bounded: MAX_FACTS.
        parts.sort();
        parts.join(";")
    }

    /// Whether `implementation` states its query text.
    pub(super) fn has_query(&self, implementation: &NamedNode) -> bool {
        self.queries.contains(implementation)
    }

    pub(super) fn terms(&self, subject: &NamedNode, property: &str) -> &[Term] {
        self.subjects
            .get(subject)
            .and_then(|properties| properties.get(property))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether a collected file states anything the pages read about
    /// `subject`.
    pub(super) fn describes(&self, subject: &NamedNode) -> bool {
        self.subjects.contains_key(subject)
    }

    /// The resources `property` names on `subject`.
    pub(super) fn nodes<'a>(
        &'a self,
        subject: &NamedNode,
        property: &str,
    ) -> impl Iterator<Item = &'a NamedNode> + use<'a> {
        self.terms(subject, property).iter().filter_map(|term| {
            match term {
                Term::NamedNode(node) => Some(node),
                _ => None,
            }
        })
    }

    /// The resources whose `property` names `object`.
    pub(super) fn naming(
        &self,
        property: &str,
        object: &NamedNode,
    ) -> &[NamedNode] {
        self.inverse
            .get(object)
            .and_then(|properties| properties.get(property))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn instances(&self, class: &str) -> &[NamedNode] {
        self.naming(RDF_TYPE, &NamedNode::new_unchecked(class))
    }

    pub(super) fn is_a(&self, subject: &NamedNode, class: &str) -> bool {
        self.nodes(subject, RDF_TYPE)
            .any(|found| found.as_str() == class)
    }

    pub(super) fn literals<'a>(
        &'a self,
        subject: &NamedNode,
        property: &str,
    ) -> impl Iterator<Item = &'a Literal> + use<'a> {
        self.terms(subject, property).iter().filter_map(|term| {
            match term {
                Term::Literal(value) => Some(value),
                _ => None,
            }
        })
    }

    /// The best text of `property`: English, else without a language, else
    /// in any language.
    pub(super) fn text(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Option<&str> {
        self.literals(subject, property)
            .filter(|value| !value.value().trim().is_empty())
            .min_by_key(|value| {
                match value.language() {
                    Some(language) if language.starts_with("en") => 0,
                    None => 1,
                    Some(_) => 2,
                }
            })
            .map(Literal::value)
    }

    fn first(&self, subject: &NamedNode, properties: &[&str]) -> Option<&str> {
        properties
            .iter()
            .find_map(|property| self.text(subject, property))
    }

    pub(super) fn label(&self, subject: &NamedNode) -> Option<&str> {
        self.first(subject, &LABELS).map(str::trim)
    }

    /// The label, when it is English or does not say what language it is.
    pub(super) fn english_label(&self, subject: &NamedNode) -> Option<&str> {
        let label = self.label(subject)?;
        LABELS
            .iter()
            .flat_map(|property| self.literals(subject, property))
            .any(|literal| {
                literal.value().trim() == label &&
                    literal
                        .language()
                        .is_none_or(|language| language.starts_with("en"))
            })
            .then_some(label)
    }

    /// The label, else the one of the term that names a data element.
    pub(super) fn named(&self, subject: &NamedNode) -> Option<String> {
        self.label(subject)
            .or_else(|| {
                [BUSINESS_TERM, PREFERRED_MANIFESTATION, MANIFESTATION]
                    .iter()
                    .find_map(|property| {
                        self.nodes(subject, property)
                            .find_map(|term| self.label(term))
                    })
            })
            .map(|label| label.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// The name, else a readable form of the IRI's last part.
    pub(super) fn title(&self, subject: &NamedNode) -> String {
        self.named(subject).unwrap_or_else(|| {
            if let Some(slug) = self.text(subject, SLUG) {
                return slug.replace(['-', '_'], " ");
            }
            // The identity of a blank node is not in its source.
            if anonymous(subject) {
                return self.description(subject).map_or_else(
                    || "Unnamed".to_owned(),
                    |text| {
                        let (words, cut) = first_words(text, 60);
                        if cut { format!("{words}…") } else { words }
                    },
                );
            }
            let iri = subject.as_str();
            let local = iri
                .rsplit(['#', '/', ':'])
                .find(|part| !part.is_empty())
                .unwrap_or(iri);
            // An identifier is not words.
            if local.contains(|c: char| c.is_ascii_digit()) {
                local.to_owned()
            } else {
                local.replace(['-', '_'], " ")
            }
        })
    }

    pub(super) fn subtitle(&self, subject: &NamedNode) -> Option<&str> {
        self.text(subject, SUBTITLE)
    }

    /// The Markdown description, if any.
    pub(super) fn markdown(&self, subject: &NamedNode) -> Option<&str> {
        self.text(subject, MARKDOWN_DESCRIPTION)
    }

    /// Every plain description, best first.
    pub(super) fn descriptions(
        &self,
        subject: &NamedNode,
    ) -> impl Iterator<Item = &str> {
        DESCRIPTIONS
            .iter()
            .filter_map(|property| self.text(subject, property))
    }

    /// The best plain description, if any.
    pub(super) fn description(&self, subject: &NamedNode) -> Option<&str> {
        self.first(subject, &DESCRIPTIONS)
    }
}

/// Whether `node` stands for a blank node of a source.
pub(super) fn anonymous(node: &NamedNode) -> bool {
    node.as_str().starts_with("urn:grapharch:skolem:")
}
