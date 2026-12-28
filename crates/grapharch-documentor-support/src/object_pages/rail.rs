//! The rail every page of one thing shows: its parts, with what each holds.
use {
    super::{
        kind::{ObjectKind, ObjectPart},
        object::Object,
        state::ThingState,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

pub(super) const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";

/// States shown beside a title, which counts the others: a line or two.
const STATES: usize = 8;

pub(super) fn count(count: usize) -> Term {
    Literal::new_typed_literal(
        count.to_string(),
        NamedNode::new_unchecked(
            "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
        ),
    )
    .into()
}

/// The rail entry of one part: what it counts and whether it has a page.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry<P> {
    /// The part it is about.
    pub part:  P,
    /// How many things the part holds.
    pub count: Option<usize>,
    /// What is said in place of the count.
    pub note:  Option<String>,
    /// Whether the part has a page.
    pub shown: bool,
}

impl<P: ObjectPart> Entry<P> {
    /// A part that always says something.
    pub fn always(part: P) -> Self {
        Self { part, count: None, note: None, shown: true }
    }

    /// A part that holds `count` things, and has no page without any.
    pub fn counted(part: P, count: usize) -> Self {
        Self {
            part,
            count: Some(count),
            note: None,
            shown: count > 0,
        }
    }

    /// Say `note` in place of the count.
    pub fn noted(mut self, note: Option<String>) -> Self {
        if note.is_some() {
            self.count = None;
            self.note = note;
        }
        self
    }

    /// Give the part a page although it may hold nothing.
    pub fn shown(mut self, shown: bool) -> Self {
        self.shown |= shown;
        self
    }
}

/// The rail of one thing.
pub struct Rail<'a, K: ObjectKind> {
    iri:         NamedNode,
    object:      &'a Object<K>,
    /// Its entries, in order.
    pub entries: Vec<Entry<K::Part>>, // bounded: ObjectKind::parts.
    /// The first states the thing is in, by name.
    // bounded: STATES.
    states: Vec<NamedNode>,
    /// How many others it is in.
    more_states: usize,
    /// Whether each part has a page of its own.
    apart:       bool,
}

impl<'a, K: ObjectKind> Rail<'a, K> {
    /// The rail of `object` with `entries`. It is in `states`, by name, and
    /// each of its parts has a page of its own when they are `apart`.
    pub fn new(
        project: &str,
        object: &'a Object<K>,
        entries: Vec<Entry<K::Part>>,
        states: &[&NamedNode],
        apart: bool,
    ) -> Self {
        Self {
            iri: identity(&format!("{}-rail", K::DOCUMENTOR), &[
                project,
                object.kind.root(),
                object.iri.as_str(),
            ]),
            object,
            entries,
            more_states: states.len().saturating_sub(STATES),
            states: states
                .iter()
                .take(STATES)
                .map(|state| ThingState::badge(project, state))
                .collect(),
            apart,
        }
    }

    /// The parts each page shows, the page of the thing itself first.
    pub fn pages(&self) -> Vec<Vec<K::Part>> {
        let parts = self
            .entries
            .iter()
            .filter(|entry| entry.shown)
            .map(|entry| entry.part);
        if self.apart {
            parts.map(|part| vec![part]).collect() // bounded: ObjectKind::parts.
        } else {
            vec![parts.collect()]
        }
    }

    fn entry(&self, part: K::Part) -> NamedNode {
        identity(&format!("{}-rail-entry", K::DOCUMENTOR), &[
            self.iri.as_str(),
            part.label(),
        ])
    }

    /// State the rail and its entries once.
    pub async fn write(
        &self,
        stream: &mut ContributionStream,
        project: &str,
    ) -> Result<()> {
        let rdf_type = NamedNode::new_unchecked(RDF_TYPE);
        let label = NamedNode::new_unchecked(LABEL);
        let text = |text: &str| Term::from(Literal::new_simple_literal(text));
        let mut facts: Vec<(NamedNode, NamedNode, Term)> = vec![
            // bounded: seven facts for each part.
            (
                self.iri.clone(),
                rdf_type.clone(),
                term("PageRail").into(),
            ),
            (
                self.iri.clone(),
                label.clone(),
                text(&format!("Parts of {}", self.object.title)),
            ),
        ];
        facts.extend(self.states.iter().map(|state| {
            (
                self.iri.clone(),
                term("railState"),
                state.clone().into(),
            )
        }));
        if self.more_states > 0 {
            facts.push((
                self.iri.clone(),
                term("moreRailStates"),
                self::count(self.more_states),
            ));
        }
        for (order, entry) in self.entries.iter().enumerate() {
            let iri = self.entry(entry.part);
            facts.extend([
                (
                    self.iri.clone(),
                    term("railEntry"),
                    iri.clone().into(),
                ),
                (
                    iri.clone(),
                    rdf_type.clone(),
                    term("RailEntry").into(),
                ),
                (
                    iri.clone(),
                    label.clone(),
                    text(entry.part.label()),
                ),
                (
                    iri.clone(),
                    term("sectionOrder"),
                    Literal::from(order as u32).into(),
                ),
            ]);
            if let Some(count) = entry.count {
                facts.push((
                    iri.clone(),
                    term("entryCount"),
                    self::count(count),
                ));
            }
            if let Some(note) = &entry.note {
                facts.push((iri.clone(), term("entryNote"), text(note)));
            }
            if entry.shown {
                let page = if self.apart {
                    entry.part
                } else {
                    K::Part::OVERVIEW
                };
                facts.push((
                    iri,
                    term("entryPage"),
                    self.object.page(project, page).into(),
                ));
            }
        }
        for (subject, predicate, object) in facts {
            stream
                .write(Quad::new(
                    subject,
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(())
    }

    /// The facts that show the rail on the page of `part`.
    pub fn on(&self, part: K::Part) -> Vec<(NamedNode, Term)> {
        let mut facts = vec![
            // bounded: three facts.
            (term("pageRail"), self.iri.clone().into()),
            (term("currentRailEntry"), self.entry(part).into()),
        ];
        if let Some(badge) = &self.object.badge {
            facts.push((
                term("titleBadge"),
                Literal::new_simple_literal(badge).into(),
            ));
        }
        facts
    }
}
