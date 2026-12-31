//! Finds the source that each finding is about.
use {
    super::{findings::Found, input::RdfSources},
    crate::{dataset::Dataset, namespace::RDF_TYPE},
    anyhow::Result,
    grapharch_rdf_io::rdf::WantedStatement,
    oxrdf::{BlankNode, NamedNode, NamedOrBlankNode, Quad, Term},
    std::collections::HashMap,
};

/// Most blank nodes between a finding and the resource that has it.
const NESTED: usize = 64;

/// The place of one finding.
#[derive(Clone, Debug)]
pub(super) struct Place {
    /// The source that has it.
    pub(super) source:  String,
    /// The named resource that it belongs to.
    pub(super) owner:   Option<NamedNode>,
    /// The statement whose line leads a reader to it.
    pub(super) line_of: Option<WantedStatement>,
    certainty:          Certainty,
}

/// How well a statement shows a finding, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Certainty {
    /// It is the statement that is wrong.
    Stated,
    /// It gives the resource its class.
    Class,
    /// It says something about the resource.
    About,
}

/// What the findings look for in every source.
struct Wanted {
    // bounded: one for each kept finding.
    statements: HashMap<Quad, Vec<usize>>,
    // bounded: one for each kept finding.
    subjects:   HashMap<NamedOrBlankNode, Vec<usize>>,
}

impl Wanted {
    fn by(findings: &[Found]) -> Self {
        let mut wanted = Self {
            statements: HashMap::new(),
            subjects:   HashMap::new(),
        };
        for (index, found) in findings.iter().enumerate() {
            if let Some(statement) = &found.statement {
                wanted
                    .statements
                    .entry(statement.clone())
                    .or_default()
                    .push(index);
            }
            let subject = match &found.focus {
                Term::NamedNode(node) => node.clone().into(),
                Term::BlankNode(node) => node.clone().into(),
                Term::Literal(_) => continue,
            };
            wanted.subjects.entry(subject).or_default().push(index);
        }
        wanted
    }
}

/// Which statement of one source refers to each blank node.
struct Owners<'a>(
    // bounded: the statements of one source.
    HashMap<&'a BlankNode, &'a Quad>,
);

impl<'a> Owners<'a> {
    fn of(statements: &'a [Quad]) -> Self {
        let mut owners = HashMap::new();
        for quad in statements {
            if let Term::BlankNode(node) = &quad.object {
                owners.entry(node).or_insert(quad);
            }
        }
        Self(owners)
    }

    /// The statement with a named subject that leads to `quad`.
    fn named(&self, mut quad: &'a Quad) -> Option<(NamedNode, &'a Quad)> {
        for _ in 0..NESTED {
            match &quad.subject {
                NamedOrBlankNode::NamedNode(owner) => {
                    return Some((owner.clone(), quad));
                },
                NamedOrBlankNode::BlankNode(node) => {
                    quad = self.0.get(node)?;
                },
            }
        }
        None
    }
}

/// Give each of `findings` its place, by reading every source once.
pub(super) async fn locate(
    dataset: &Dataset,
    sources: &RdfSources,
    findings: &mut [Found],
) -> Result<()> {
    if findings.is_empty() {
        return Ok(());
    }
    let wanted = Wanted::by(findings);
    for source in &sources.0 {
        let statements = source.statements(dataset).await?;
        let owners = Owners::of(&statements);
        for quad in &statements {
            let about = if quad.predicate.as_str() == RDF_TYPE {
                Certainty::Class
            } else {
                Certainty::About
            };
            for (certainty, indexes) in [
                (Certainty::Stated, wanted.statements.get(quad)),
                (about, wanted.subjects.get(&quad.subject)),
            ] {
                for index in indexes.into_iter().flatten() {
                    let place = &mut findings[*index].place;
                    if place
                        .as_ref()
                        .is_some_and(|place| place.certainty <= certainty)
                    {
                        continue;
                    }
                    let owner = owners.named(quad);
                    *place = Some(Place {
                        source: source.name.clone(),
                        line_of: owner.as_ref().map(|(subject, quad)| {
                            WantedStatement {
                                subject:   subject.clone(),
                                predicate: quad.predicate.clone(),
                                object:    quad.object.clone(),
                            }
                        }),
                        owner: owner.map(|(owner, _)| owner),
                        certainty,
                    });
                }
            }
        }
    }
    Ok(())
}
