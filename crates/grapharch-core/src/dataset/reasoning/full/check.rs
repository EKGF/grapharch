//! What the last full run did, for a reader of its findings.
use {
    super::run::FACTS,
    crate::{
        dataset::{CONTROL, Dataset, identity},
        namespace::term,
    },
    anyhow::{Context, Result},
    oxrdf::{NamedNode, Term},
};

/// The numbers of a full run that ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataCheck {
    /// The RDF sources that were read.
    pub sources: u64,
    /// The different statements in them.
    pub stated:  u64,
    /// The facts that follow from them.
    pub derived: u64,
    /// The version of inference-engine.
    pub engine:  String,
}

impl DataCheck {
    /// What the last full run over the sources of `project` did, or nothing
    /// when there is no such run: the project has no RDF source, turns the
    /// run off, or has a run that did not end.
    pub async fn read(
        dataset: &Dataset,
        project: &NamedNode,
    ) -> Result<Option<Self>> {
        let owner = identity("contribution", &[
            project.as_str(),
            FACTS,
            project.as_str(),
        ]);
        let mut rows = dataset
            .select(format!(
                "SELECT ?sources ?stated ?derived ?engine WHERE {{ GRAPH \
                 <{CONTROL}> {{ {owner} {} ?version . ?version {} ?attempt . \
                 ?graph {} ?attempt }} GRAPH ?graph {{ ?run {} ?sources ; {} \
                 ?stated ; {} ?derived ; {} ?engine }} }} LIMIT 1",
                term("head"),
                term("data"),
                term("attempt"),
                term("checkedSources"),
                term("statedFacts"),
                term("derivedFacts"),
                term("reasonEngine"),
            ))
            .await?;
        let Some(row) = rows.next().await? else {
            return Ok(None);
        };
        let text = |name: &str| {
            match &row[name] {
                Term::Literal(value) => Ok(value.value().to_owned()),
                other => anyhow::bail!("{name} of a run is {other}"),
            }
        };
        let count = |name: &str| {
            text(name)?
                .parse()
                .with_context(|| format!("{name} of a run is no number"))
        };
        Ok(Some(Self {
            sources: count("sources")?,
            stated:  count("stated")?,
            derived: count("derived")?,
            engine:  text("engine")?,
        }))
    }
}
