//! Scope membership of configured collector uses, bound from the subjects of
//! the fragments they actually contributed. Collectors never choose scopes.
use {
    anyhow::{Result, bail, ensure},
    async_trait::async_trait,
    grapharch_core::{
        dataset::{Dataset, Stage},
        documentor::Documentor,
        fragment_scopes,
        namespace::term,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
};

/// Engine processor owning collector-use scope bindings.
pub const PROCESSOR: &str = "urn:grapharch:scope-inclusion";
const SUBJECTS_PER_FRAGMENT: usize = 64;

/// Write `scope ga:include subject` for every collector use with
/// `ga:includedIn`, reading the uses from a definitions-only view and the
/// fragment subjects from the collected KG.
pub struct ScopeInclusionDocumentor<'a> {
    dataset:     &'a Dataset,
    definitions: &'a RevisionView,
    project:     &'a NamedNode,
}

impl<'a> ScopeInclusionDocumentor<'a> {
    /// Bind the collector uses of `definitions` to their scopes.
    pub fn new(
        dataset: &'a Dataset,
        definitions: &'a RevisionView,
        project: &'a NamedNode,
    ) -> Self {
        Self { dataset, definitions, project }
    }
}

#[async_trait]
impl Documentor for ScopeInclusionDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, definitions, project } = *self;
        let collected = dataset.snapshot_for(project.as_str()).await?;
        let view = RevisionView::new(dataset.clone(), collected.clone());
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                &format!("scope-inclusion-v1:{collected}"),
                Stage::Document,
            )
            .await?;
        match write(definitions, &view, project, &mut stream).await {
            Ok(()) => stream.complete().await,
            Err(error) => {
                stream.abort().await?;
                Err(error)
            },
        }
    }
}

async fn write(
    definitions: &RevisionView,
    view: &RevisionView,
    project: &NamedNode,
    stream: &mut ContributionStream,
) -> Result<()> {
    let mut uses = Vec::new(); // bounded: the configured collector budget.
    let mut rows = definitions.objects(project, "collector").await?;
    while let Some(row) = rows.next().await? {
        ensure!(
            uses.len() < grapharch_core::COLLECTOR_USES,
            "{project} exceeds the configured collector budget"
        );
        let Term::NamedNode(processor) = &row["value"] else {
            bail!("{project} ga:collector must identify an IRI")
        };
        uses.push(processor.clone());
    }
    uses.sort();
    for processor in &uses {
        let fragment = match definitions.optional(processor, "fragment").await?
        {
            Some(Term::NamedNode(fragment)) => fragment,
            Some(_) => bail!("{processor} ga:fragment must be an IRI"),
            None => {
                ensure!(
                    grapharch_core::scopes(definitions, processor)
                        .await?
                        .is_empty(),
                    "{processor} ga:includedIn requires its ga:fragment"
                );
                continue;
            },
        };
        let scopes = fragment_scopes(definitions, processor, &fragment).await?;
        let mut subjects = view.objects(&fragment, "subject").await?;
        let mut count = 0;
        while let Some(row) = subjects.next().await? {
            count += 1;
            ensure!(
                count <= SUBJECTS_PER_FRAGMENT,
                "{fragment} exceeds the {SUBJECTS_PER_FRAGMENT}-subject budget"
            );
            let Term::NamedNode(subject) = &row["value"] else {
                bail!("{fragment} ga:subject must be an IRI")
            };
            for scope in &scopes {
                stream
                    .write(Quad::new(
                        scope.clone(),
                        term("include"),
                        subject.clone(),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        }
        ensure!(
            count > 0,
            "{processor} ga:includedIn: no collected fragment {fragment} with \
             a ga:subject"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
