//! The rail every page of one thing shows: its parts, with what each holds.
use {
    super::{
        facts::Facts,
        kind::Part,
        lifecycle::{current_states, phase},
        object::{Object, ObjectBody},
    },
    anyhow::Result,
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";

/// States shown beside a title, which counts the others: a line or two.
const STATES: usize = 8;

fn count(count: usize) -> Term {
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
pub(super) struct Entry {
    pub(super) part:  Part,
    pub(super) count: Option<usize>,
    pub(super) note:  Option<String>,
    pub(super) shown: bool,
}

impl Entry {
    /// A part that always says something.
    pub(super) fn always(part: Part) -> Self {
        Self { part, count: None, note: None, shown: true }
    }

    /// A part that holds `count` things, and has no page without any.
    pub(super) fn counted(part: Part, count: usize) -> Self {
        Self {
            part,
            count: Some(count),
            note: None,
            shown: count > 0,
        }
    }

    /// Say `note` in place of the count.
    pub(super) fn noted(mut self, note: Option<String>) -> Self {
        if note.is_some() {
            self.count = None;
            self.note = note;
        }
        self
    }

    /// Give the part a page although it may hold nothing.
    pub(super) fn shown(mut self, shown: bool) -> Self {
        self.shown |= shown;
        self
    }
}

pub(super) struct Rail<'a> {
    iri:                NamedNode,
    object:             &'a Object,
    pub(super) entries: Vec<Entry>, // bounded: Kind::parts.
    /// The first states the thing is in, by name.
    // bounded: STATES.
    states: Vec<NamedNode>,
    /// How many others it is in.
    more_states:        usize,
    /// Whether each part has a page of its own.
    apart:              bool,
}

impl<'a> Rail<'a> {
    pub(super) fn new(
        project: &str,
        body: &'a dyn ObjectBody,
        apart: bool,
    ) -> Self {
        let object = body.object();
        let site = body.site();
        let states = site.by_title(current_states(site.facts, &object.iri));
        Self {
            iri: identity("use-case-rail", &[
                project,
                object.kind.root(),
                object.iri.as_str(),
            ]),
            object,
            entries: body.entries(),
            more_states: states.len().saturating_sub(STATES),
            states: states
                .into_iter()
                .take(STATES)
                .map(|state| Self::state(project, state))
                .collect(),
            apart,
        }
    }

    /// The badge of `state`, which all things in that state share.
    fn state(project: &str, state: &NamedNode) -> NamedNode {
        identity("thing-state", &[project, state.as_str()])
    }

    /// State the badge of `state` once for the website.
    pub(super) async fn write_state(
        stream: &mut ContributionStream,
        project: &str,
        facts: &Facts,
        state: &NamedNode,
    ) -> Result<()> {
        let iri = Self::state(project, state);
        let text = |text: &str| Term::from(Literal::new_simple_literal(text));
        let mut stated: Vec<(NamedNode, Term)> = vec![
            // bounded: four facts.
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("ThingState").into(),
            ),
            (
                NamedNode::new_unchecked(LABEL),
                text(&facts.title(state)),
            ),
        ];
        if let Some((phase, position)) = phase(facts, state) {
            stated.push((term("statePhase"), text(&phase)));
            stated.push((term("statePhaseOrder"), count(position)));
        }
        for (predicate, object) in stated {
            stream
                .write(Quad::new(
                    iri.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(())
    }

    /// The parts each page shows, the page of the thing itself first.
    pub(super) fn pages(&self) -> Vec<Vec<Part>> {
        let parts = self
            .entries
            .iter()
            .filter(|entry| entry.shown)
            .map(|entry| entry.part);
        if self.apart {
            parts.map(|part| vec![part]).collect() // bounded: Kind::parts.
        } else {
            vec![parts.collect()]
        }
    }

    fn entry(&self, part: Part) -> NamedNode {
        identity("use-case-rail-entry", &[
            self.iri.as_str(),
            part.label(),
        ])
    }

    /// State the rail and its entries once.
    pub(super) async fn write(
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
                    Part::Overview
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
    pub(super) fn on(&self, part: Part) -> Vec<(NamedNode, Term)> {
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
