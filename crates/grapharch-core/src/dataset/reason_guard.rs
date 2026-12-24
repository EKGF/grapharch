//! Reasoning publication guards share the source-write transaction boundary.
use {
    super::{
        Attempt,
        CONTROL,
        Stage,
        backend::{BackendStore, Transaction},
    },
    crate::namespace::term,
    anyhow::{Result, ensure},
    oxigraph::sparql::QueryResults,
    oxrdf::{NamedNode, Quad, Term},
    std::{collections::HashSet, io},
};

impl Attempt {
    pub(super) async fn bind_reason_input(
        &self,
        input: &NamedNode,
        project: &str,
    ) -> Result<()> {
        ensure!(
            matches!(self.stage, Stage::Reason),
            "input binding requires a reasoning contribution"
        );
        let attempt = self.clone();
        let input = input.clone();
        let project = NamedNode::new(project)?;
        self.dataset
            .run(move |store| {
                store.transaction::<_, io::Error>(|mut tx| {
                    let QueryResults::Boolean(true) = tx.query(&format!(
                        "ASK {{ GRAPH <{CONTROL}> {{ {} {} {} . {} {} \
                         {project} }} }}",
                        attempt.owner,
                        term("pending"),
                        attempt.id,
                        attempt.id,
                        term("project")
                    ))?
                    else {
                        return Err(io::Error::other(
                            "reason attempt is superseded or belongs to a \
                             different project",
                        ));
                    };
                    tx.insert(
                        Quad::new(
                            attempt.id.clone(),
                            term("reasonInput"),
                            input.clone(),
                            NamedNode::new_unchecked(CONTROL),
                        )
                        .as_ref(),
                    )?;
                    // The new binding is not read back: its terms are not
                    // decodable before the commit.
                    ReasonInput {
                        snapshot: input.clone(),
                        project:  project.clone(),
                    }
                    .check(&tx)
                })?;
                Ok(())
            })
            .await
    }
}

/// Reads the control graph of a store or of a transaction on it.
trait Control {
    fn read(&self, query: &str) -> io::Result<QueryResults<'_>>;

    fn holds(&self, pattern: &str) -> io::Result<bool> {
        match self.read(&format!("ASK {{ {pattern} }}"))? {
            QueryResults::Boolean(found) => Ok(found),
            _ => Err(io::Error::other("expected ASK result")),
        }
    }

    /// The distinct bindings of `names` in `pattern`, all of them IRIs.
    fn nodes<const N: usize>(
        &self,
        names: [&str; N],
        pattern: &str,
    ) -> io::Result<HashSet<[NamedNode; N]>> {
        let QueryResults::Solutions(rows) = self.read(&format!(
            "SELECT ?{} WHERE {{ {pattern} }}",
            names.join(" ?")
        ))?
        else {
            return Err(io::Error::other("expected SELECT result"));
        };
        let mut found = HashSet::new(); // bounded: one per contribution.
        for row in rows {
            let row = row.map_err(io::Error::other)?;
            let mut nodes = Vec::with_capacity(N); // bounded: N columns.
            for name in names {
                let Some(Term::NamedNode(node)) = row.get(name) else {
                    return Err(io::Error::other("control row without an IRI"));
                };
                nodes.push(node.clone());
            }
            found.extend(<[NamedNode; N]>::try_from(nodes));
        }
        Ok(found)
    }
}

impl Control for BackendStore {
    fn read(&self, query: &str) -> io::Result<QueryResults<'_>> {
        self.query(query)
    }
}

impl Control for Transaction<'_, '_> {
    fn read(&self, query: &str) -> io::Result<QueryResults<'_>> {
        self.query(query)
    }
}

/// The collected contributions one inference was computed from.
#[derive(PartialEq, Eq, Hash)]
struct ReasonInput {
    snapshot: NamedNode,
    project:  NamedNode,
}

impl ReasonInput {
    /// Whether the contributions in `heads` are no longer those of this
    /// input: one of its own is gone, or the project collected another.
    ///
    /// Each part is read once and compared here. As one query with nested
    /// `EXISTS` the time grew with the square of the contributions.
    fn is_changed(
        &self,
        control: &impl Control,
        heads: &NamedNode,
    ) -> io::Result<bool> {
        let contributions = |graph: &NamedNode| {
            control.nodes(
                ["owner", "version"],
                &format!(
                    "GRAPH {graph} {{ ?owner {} ?version }}",
                    term("head")
                ),
            )
        };
        let input = contributions(&self.snapshot)?;
        let current = contributions(heads)?;
        if !input.is_subset(&current) {
            return Ok(true);
        }
        if input.len() == current.len() {
            return Ok(false);
        }
        let collected = control.nodes(
            ["version"],
            &format!(
                "GRAPH <{CONTROL}> {{ ?version {} ?attempt . ?attempt {} {} ; \
                 {} \"collect\" }}",
                term("data"),
                term("project"),
                self.project,
                term("stage")
            ),
        )?;
        Ok(current.difference(&input).any(|[_, version]| {
            collected.contains(std::slice::from_ref(version))
        }))
    }

    /// Fail when this input changed or its project is still collecting.
    fn check(&self, tx: &Transaction<'_, '_>) -> io::Result<()> {
        let unfinished = |state: &str| {
            tx.holds(&format!(
                "GRAPH <{CONTROL}> {{ ?owner {} ?attempt . ?attempt {} {} ; \
                 {} \"collect\" }}",
                term(state),
                term("project"),
                self.project,
                term("stage")
            ))
        };
        if unfinished("pending")? ||
            unfinished("failed")? ||
            self.is_changed(tx, &NamedNode::new_unchecked(CONTROL))?
        {
            return Err(io::Error::other(
                "reasoning input changed or has incomplete collection",
            ));
        }
        Ok(())
    }
}

/// The inputs that the reasoning attempts matching `pattern` are bound to.
fn inputs(
    control: &impl Control,
    pattern: &str,
) -> io::Result<HashSet<ReasonInput>> {
    Ok(control
        .nodes(["input", "project"], pattern)?
        .into_iter()
        .map(|[snapshot, project]| ReasonInput { snapshot, project })
        .collect())
}

pub(super) fn check_pending_input(
    tx: &Transaction<'_, '_>,
    attempt: &Attempt,
) -> io::Result<()> {
    if !matches!(attempt.stage, Stage::Reason) {
        return Ok(());
    }
    let bound = inputs(
        tx,
        &format!(
            "GRAPH <{CONTROL}> {{ {} {} ?input ; {} ?project }}",
            attempt.id,
            term("reasonInput"),
            term("project")
        ),
    )?;
    if bound.is_empty() {
        return Err(io::Error::other(
            "reasoning attempt has no immutable input binding",
        ));
    }
    bound.iter().try_for_each(|input| input.check(tx))
}

pub(super) fn check_capture(
    store: &BackendStore,
    capture: &NamedNode,
) -> Result<()> {
    // The graphs of a project are reasoned over from the same input.
    let bound = inputs(
        store,
        &format!(
            "GRAPH {capture} {{ ?reasonOwner {} ?reasonVersion }} GRAPH \
             <{CONTROL}> {{ ?reasonVersion {} ?reasonAttempt . ?reasonAttempt \
             {} \"reason\" ; {} ?input ; {} ?project }}",
            term("head"),
            term("data"),
            term("stage"),
            term("reasonInput"),
            term("project")
        ),
    )?;
    for input in &bound {
        ensure!(
            !input.is_changed(store, capture)?,
            "reasoning contribution is stale; recompute from current \
             collected input"
        );
    }
    Ok(())
}
