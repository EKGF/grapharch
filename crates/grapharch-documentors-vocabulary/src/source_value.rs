//! The Markdown of one RDF value as its source states it: anonymous values
//! are written out, lists as sequences. Any RDF graph has such a text: a value
//! that contains itself is marked where it would repeat, and a malformed list
//! continues with the statements of its broken cell.
use {
    super::{
        annotated_term::{AnnotatedTermDocumentor, code},
        query_caption::QueryCaption,
        shacl_queries::{Queries, QueryOwner},
        value_defects::ValueDefects,
    },
    anyhow::{Context, Result, ensure},
    futures::future::BoxFuture,
    grapharch_core::{
        anonymous_order::{AnonymousOrder, ExpressionLimit, MAX_DEPTH},
        namespace::RDF_TYPE,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term, vocab::rdf},
    std::collections::HashSet,
};

/// Shown where a value would repeat within itself.
const REPEATS: &str = "*(repeats the value it is part of)*";
/// Shown for an anonymous value without statements.
const EMPTY: &str = "`[]`";

type Fact = (NamedNode, Term);

/// Writes the values of one term.
pub(crate) struct SourceValues<'a> {
    pub(crate) term:       &'a AnnotatedTermDocumentor,
    pub(crate) view:       &'a RevisionView,
    /// The documented terms the values name.
    pub(crate) references: &'a mut HashSet<NamedNode>,
    pub(crate) queries:    &'a mut Queries,
    pub(crate) defects:    &'a mut ValueDefects,
    /// The anonymous values around the one being written.
    // bounded: MAX_DEPTH values and the cells of their lists.
    enclosing: HashSet<NamedNode>,
}

/// The next step after one cell of a list.
enum Rest {
    End,
    Cell(NamedNode),
}

impl<'a> SourceValues<'a> {
    pub(crate) fn new(
        term: &'a AnnotatedTermDocumentor,
        view: &'a RevisionView,
        references: &'a mut HashSet<NamedNode>,
        queries: &'a mut Queries,
        defects: &'a mut ValueDefects,
    ) -> Self {
        Self {
            term,
            view,
            references,
            queries,
            defects,
            enclosing: HashSet::new(),
        }
    }

    pub(crate) async fn text(&mut self, value: &Term) -> Result<String> {
        self.value(value, 0).await
    }

    fn value<'b>(
        &'b mut self,
        value: &'b Term,
        depth: usize,
    ) -> BoxFuture<'b, Result<String>> {
        Box::pin(async move {
            ensure!(
                depth <= MAX_DEPTH,
                ExpressionLimit::new(format!(
                    "anonymous RDF expression exceeds depth budget for {}",
                    self.term.subject
                ))
            );
            match value {
                Term::NamedNode(node)
                    if AnonymousOrder::is_anonymous(value) =>
                {
                    if !self.enclosing.insert(node.clone()) {
                        self.defects.cyclic();
                        return Ok(REPEATS.into())
                    }
                    let facts = self.facts(node).await?;
                    let text = if facts.is_empty() {
                        EMPTY.into()
                    } else if facts.iter().any(|(predicate, _)| {
                        *predicate == rdf::FIRST || *predicate == rdf::REST
                    }) {
                        self.list(facts, depth).await?
                    } else {
                        let statements = self
                            .statements(facts.iter(), &facts, depth)
                            .await?;
                        format!("({})", statements.join("; "))
                    };
                    self.enclosing.remove(node);
                    Ok(text)
                },
                Term::NamedNode(node) if *node == rdf::NIL => Ok("()".into()),
                Term::NamedNode(node) => {
                    Ok(self.term.resource(node, self.references))
                },
                Term::Literal(value) => Ok(self.defects.literal(value)),
                Term::BlankNode(_) => {
                    anyhow::bail!(
                        "a blank node of {} is not skolemized",
                        self.term.subject
                    )
                },
            }
        })
    }

    async fn facts(&self, node: &NamedNode) -> Result<Vec<Fact>> {
        let order = AnonymousOrder::new(&self.term.dataset, self.view);
        order
            .arrange(order.facts(node).await?)
            .await
            .with_context(|| format!("ordering facts of {}", self.term.subject))
    }

    /// `shown` of an anonymous resource's `facts`, each as its predicate and
    /// value.
    async fn statements<'b>(
        &mut self,
        shown: impl Iterator<Item = &'b Fact> + Send,
        facts: &[Fact],
        depth: usize,
    ) -> Result<Vec<String>> {
        let caption = QueryCaption::from_facts(facts, &self.term.language);
        let mut statements = Vec::new(); // bounded: MAX_FACTS.
        for (predicate, value) in shown {
            self.defects.check(predicate, value);
            let captured = self.queries.capture(
                predicate,
                value,
                QueryOwner::Anonymous(&caption),
            )?;
            let text = match captured {
                Some(link) => link,
                None => self.value(value, depth + 1).await?,
            };
            statements.push(format!(
                "{}: {text}",
                code(&self.term.compact(predicate))
            ));
        }
        Ok(statements)
    }

    /// The list whose first cell states `facts`.
    async fn list(
        &mut self,
        mut facts: Vec<Fact>,
        depth: usize,
    ) -> Result<String> {
        let mut items = Vec::new(); // bounded: 4096 items.
        let mut cells = Vec::new(); // bounded: 4096 items.
        loop {
            ensure!(
                items.len() < 4096,
                ExpressionLimit::new(format!(
                    "RDF collection exceeds 4096-item budget for {}",
                    self.term.subject
                ))
            );
            let Some((first, rest)) = Self::cell(&facts) else {
                self.defects.malformed_list();
                let statements =
                    self.statements(facts.iter(), &facts, depth).await?;
                items.push(
                    if statements.is_empty() {
                        EMPTY.into()
                    } else {
                        format!("({})", statements.join("; "))
                    },
                );
                break;
            };
            let mut item = self.value(&first, depth + 1).await?;
            let others = facts.iter().filter(|(predicate, value)| {
                *predicate != rdf::FIRST &&
                    *predicate != rdf::REST &&
                    !(predicate.as_str() == RDF_TYPE &&
                        *value == Term::from(rdf::LIST))
            });
            let annotations = self.statements(others, &facts, depth).await?;
            if !annotations.is_empty() {
                item.push_str(&format!(
                    " (list-cell annotations: {})",
                    annotations.join("; ")
                ));
            }
            items.push(item);
            let Rest::Cell(next) = rest else { break };
            if !self.enclosing.insert(next.clone()) {
                self.defects.cyclic();
                items.push(REPEATS.into());
                break;
            }
            facts = self.facts(&next).await?;
            cells.push(next);
        }
        for cell in cells {
            self.enclosing.remove(&cell);
        }
        Ok(format!("({})", items.join(", ")))
    }

    /// The item and the rest of a well-formed list cell.
    fn cell(facts: &[Fact]) -> Option<(Term, Rest)> {
        let only = |wanted| {
            let mut values = facts
                .iter()
                .filter(|(predicate, _)| predicate.as_ref() == wanted)
                .map(|(_, value)| value);
            values.next().filter(|_| values.next().is_none())
        };
        let first = only(rdf::FIRST)?.clone();
        match only(rdf::REST)? {
            Term::NamedNode(rest) if *rest == rdf::NIL => {
                Some((first, Rest::End))
            },
            Term::NamedNode(rest) => Some((first, Rest::Cell(rest.clone()))),
            _ => None,
        }
    }
}
