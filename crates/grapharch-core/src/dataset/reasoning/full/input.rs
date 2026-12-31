//! The statements of the project's RDF sources.
use {
    super::super::nodes,
    crate::{
        dataset::{CONTROL, Dataset, identity, is_identity},
        namespace::term,
    },
    anyhow::{Context, Result, bail},
    grapharch_rdf_io::rdf::TermBridge,
    inference_engine::engine::StatementSource,
    oxrdf::{GraphName, NamedNode, NamedOrBlankNode, Quad, Term},
    rdf_structural_model as model,
    std::io,
};

/// Statements that are given to the engine together.
const TOGETHER: usize = 1024;

/// The current contribution of one source that states RDF.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RdfSource {
    /// The source, as the contribution names it.
    pub(super) name: String,
    version:         NamedNode,
    /// The graphs of the store that hold its statements.
    // bounded: one for each graph that one source names.
    graphs: Vec<NamedNode>,
}

impl RdfSource {
    /// What the source states, in an order that depends on nothing else.
    // bounded: the statements of one source, which has a byte limit.
    pub(super) async fn statements(
        &self,
        dataset: &Dataset,
    ) -> Result<Vec<Quad>> {
        let graphs: Vec<_> =
            self.graphs.iter().map(ToString::to_string).collect();
        let mut rows = dataset
            .select(format!(
                "SELECT ?s ?p ?o WHERE {{ VALUES ?g {{ {} }} GRAPH ?g {{ ?s \
                 ?p ?o }} }}",
                graphs.join(" ")
            ))
            .await?;
        let mut statements = Vec::new();
        while let Some(row) = rows.next().await? {
            let subject: NamedOrBlankNode = match &row["s"] {
                Term::NamedNode(node) => node.clone().into(),
                Term::BlankNode(node) => node.clone().into(),
                Term::Literal(_) => bail!("a literal cannot be a subject"),
            };
            let Term::NamedNode(predicate) = &row["p"] else {
                bail!("a predicate must be an IRI")
            };
            let statement = nodes::as_written(Quad::new(
                subject,
                predicate.clone(),
                row["o"].clone(),
                GraphName::DefaultGraph,
            ));
            // GraphArch's own statements about the source.
            if let NamedOrBlankNode::NamedNode(node) = &statement.subject &&
                is_identity(node)
            {
                continue;
            }
            statements.push(statement);
        }
        statements.sort_by_cached_key(ToString::to_string);
        statements.dedup();
        Ok(statements)
    }
}

/// The RDF sources of one project, in the order of their names.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RdfSources(
    // bounded: the source files that discovery and configuration select.
    pub(super) Vec<RdfSource>,
);

impl RdfSources {
    pub(super) async fn of(
        dataset: &Dataset,
        project: &NamedNode,
    ) -> Result<Self> {
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?name ?version ?graph WHERE {{ GRAPH \
                 <{CONTROL}> {{ ?owner {} true ; {} ?version . ?version {} \
                 ?attempt . ?attempt {} {project} ; {} ?name . ?graph {} \
                 ?attempt }} }} ORDER BY ?name ?version ?graph",
                term("statesRdf"),
                term("head"),
                term("data"),
                term("project"),
                term("source"),
                term("attempt"),
            ))
            .await?;
        let mut sources: Vec<RdfSource> = Vec::new();
        while let Some(row) = rows.next().await? {
            let (
                Term::Literal(name),
                Term::NamedNode(version),
                Term::NamedNode(graph),
            ) = (&row["name"], &row["version"], &row["graph"])
            else {
                bail!("a contribution without a source or graph")
            };
            match sources.last_mut() {
                Some(last) if last.version == *version => {
                    last.graphs.push(graph.clone());
                },
                _ => {
                    sources.push(RdfSource {
                        name:    name.value().to_owned(),
                        version: version.clone(),
                        graphs:  vec![graph.clone()],
                    })
                },
            }
        }
        Ok(Self(sources))
    }

    /// Identifies what the sources state now, and `rules` that are used.
    pub(super) fn revision(&self, rules: &str) -> NamedNode {
        let mut parts = vec![rules]; // bounded: one for each source.
        parts.extend(self.0.iter().map(|source| source.version.as_str()));
        identity("inference-revision", &parts)
    }
}

/// Gives the engine the statements of one source after the other. The same
/// sources always give the same order, so the same results.
pub(super) struct StatedRdf<'a> {
    dataset: &'a Dataset,
    sources: std::slice::Iter<'a, RdfSource>,
    // bounded: the statements of one source.
    left:    std::vec::IntoIter<Quad>,
    bridge:  TermBridge,
}

impl<'a> StatedRdf<'a> {
    pub(super) fn of(dataset: &'a Dataset, sources: &'a RdfSources) -> Self {
        Self {
            dataset,
            sources: sources.0.iter(),
            left: Vec::new().into_iter(),
            bridge: TermBridge::of_dataset(),
        }
    }

    async fn read(&mut self) -> Result<Option<Vec<model::Quad>>> {
        while self.left.as_slice().is_empty() {
            let Some(source) = self.sources.next() else {
                return Ok(None);
            };
            self.left = source.statements(self.dataset).await?.into_iter();
        }
        // bounded: TOGETHER statements.
        self.left
            .by_ref()
            .take(TOGETHER)
            .map(|quad| {
                self.bridge
                    .model_quad(&quad)
                    .with_context(|| format!("cannot reason over {quad}"))
            })
            .collect::<Result<_>>()
            .map(Some)
    }
}

impl StatementSource for StatedRdf<'_> {
    type Error = io::Error;

    async fn next(&mut self) -> io::Result<Option<Vec<model::Quad>>> {
        self.read().await.map_err(io::Error::other)
    }
}
