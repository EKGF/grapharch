//! Reasoning publication guards share the source-write transaction boundary.
use {
    super::{
        Attempt,
        CONTROL,
        Stage,
        backend::{BackendStore, Transaction},
    },
    crate::publication::core::namespace::term,
    anyhow::{Result, ensure},
    oxigraph::sparql::QueryResults,
    oxrdf::{NamedNode, Quad},
    std::io,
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
                    check_pending_input(&tx, &attempt)?;
                    Ok(())
                })?;
                Ok(())
            })
            .await
    }
}

fn changed(heads: &str) -> String {
    format!(
        "{{ GRAPH ?input {{ ?owner {head} ?version }} FILTER NOT EXISTS {{ \
         GRAPH {heads} {{ ?owner {head} ?version }} }} }} UNION {{ GRAPH \
         {heads} {{ ?owner {head} ?version }} GRAPH <{CONTROL}> {{ ?version \
         {data} ?sourceAttempt . ?sourceAttempt {project} ?project ; {stage} \
         \"collect\" }} FILTER NOT EXISTS {{ GRAPH ?input {{ ?owner {head} \
         ?version }} }} }}",
        head = term("head"),
        data = term("data"),
        project = term("project"),
        stage = term("stage")
    )
}

pub(super) fn check_pending_input(
    tx: &Transaction<'_, '_>,
    attempt: &Attempt,
) -> io::Result<()> {
    if !matches!(attempt.stage, Stage::Reason) {
        return Ok(());
    }
    let binding = format!(
        "GRAPH <{CONTROL}> {{ {} {} ?input ; {} ?project }}",
        attempt.id,
        term("reasonInput"),
        term("project")
    );
    let QueryResults::Boolean(true) =
        tx.query(&format!("ASK {{ {binding} }}"))?
    else {
        return Err(io::Error::other(
            "reasoning attempt has no immutable input binding",
        ));
    };
    let changed = changed(&format!("<{CONTROL}>"));
    let query = format!(
        "ASK {{ {binding} FILTER EXISTS {{ {{ {changed} }} UNION {{ GRAPH \
         <{CONTROL}> {{ ?sourceOwner ?state ?sourceAttempt . ?sourceAttempt \
         {} ?project ; {} \"collect\" . VALUES ?state {{ {} {} }} }} }} }} }}",
        term("project"),
        term("stage"),
        term("pending"),
        term("failed")
    );
    if let QueryResults::Boolean(true) = tx.query(&query)? {
        return Err(io::Error::other(
            "reasoning input changed or has incomplete collection",
        ));
    }
    Ok(())
}

pub(super) fn check_capture(
    store: &BackendStore,
    capture: &NamedNode,
) -> Result<()> {
    let changed = changed(&capture.to_string());
    let query = format!(
        "ASK {{ GRAPH {capture} {{ ?reasonOwner {} ?reasonVersion }} GRAPH \
         <{CONTROL}> {{ ?reasonVersion {} ?reasonAttempt . ?reasonAttempt {} \
         \"reason\" ; {} ?input ; {} ?project }} FILTER EXISTS {{ {changed} \
         }} }}",
        term("head"),
        term("data"),
        term("stage"),
        term("reasonInput"),
        term("project")
    );
    ensure!(
        !matches!(store.query(&query)?, QueryResults::Boolean(true)),
        "reasoning contribution is stale; recompute from current collected \
         input"
    );
    Ok(())
}
