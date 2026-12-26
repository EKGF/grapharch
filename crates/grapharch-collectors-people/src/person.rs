//! Explicitly enabled collectors that resolve people referenced by already
//! collected contributions to their public records.
//!
//! Network access happens only for a project that declares a
//! `ga:CollectorUse` of `ga:OrcidPersonCollector` or
//! `ga:GitHubContributorCollector`. Each configured use names its API base URL
//! as `ga:source`. These collectors run after the source collectors of a
//! build, because the references they resolve are source assertions.
mod api;
mod failures;
mod github;
mod history;
mod orcid;

pub use failures::PERSON_SERVICE_UNAVAILABLE;
use {
    anyhow::{Result, bail, ensure},
    failures::Failures,
    grapharch_core::{
        Collector,
        collect_all,
        collector_kind::CollectorKind,
        dataset::Dataset,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
    std::{path::PathBuf, sync::Arc},
};

const DCT: &str = "http://purl.org/dc/terms/";
const PROV: &str = "http://www.w3.org/ns/prov#";
const SCHEMA: &str = "https://schema.org/";
const XSD_INTEGER: &str = "http://www.w3.org/2001/XMLSchema#integer";

/// Collect the public records of every configured person collector use.
/// `checkouts` are the local Git repositories of the build, which name the
/// authors when GitHub does not answer.
pub async fn collect(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    checkouts: &[PathBuf],
    concurrency: usize,
) -> Result<()> {
    let people = People::configured(dataset, project, checkouts).await?;
    collect_all(people.collectors.clone(), writer, concurrency).await?;
    collect_all(people.issues(), writer, concurrency).await
}

/// The configured person collectors of one build.
pub struct People {
    /// One collector per referenced person (ORCID) or source repository
    /// (GitHub). Callers that track contribution ownership register these
    /// before running them.
    // bounded: 32 uses, each capped by its own limit.
    pub collectors: Vec<Arc<dyn Collector>>,
    // bounded: one per use.
    failures:       Vec<Failures>,
}

impl People {
    /// Bind the collectors to what is collected so far.
    pub async fn configured(
        dataset: &Dataset,
        project: &str,
        checkouts: &[PathBuf],
    ) -> Result<Self> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project).await?,
        );
        let mut uses =
            view.objects(&NamedNode::new(project)?, "collector").await?;
        let mut people =
            Self { collectors: Vec::new(), failures: Vec::new() };
        let mut count = 0;
        while let Some(row) = uses.next().await? {
            count += 1;
            ensure!(
                count <= 32,
                "configured sources exceed 32-source budget"
            );
            let Term::NamedNode(processor) = &row["value"] else {
                bail!("configured collector must be an IRI")
            };
            let kind = CollectorKind::from_node(
                &view.node(processor, "collectorType").await?,
            )?;
            if !kind.reads_collected_people() {
                continue;
            }
            let service = view.text(processor, "source").await?;
            let endpoint = api::Endpoint::try_new(&service)?;
            let failures = Failures::of(project, processor, &service);
            people.collectors.extend(match kind {
                CollectorKind::OrcidPerson => {
                    orcid::collectors(
                        dataset, &view, project, processor, endpoint, &failures,
                    )
                    .await?
                },
                CollectorKind::GitHubContributor => {
                    github::collectors(
                        dataset, &view, project, processor, endpoint,
                        &failures, checkouts,
                    )
                    .await?
                },
                _ => {
                    unreachable!("person collector kinds are matched above")
                },
            });
            people.failures.push(failures);
        }
        Ok(people)
    }

    /// The collectors that report the services which did not answer: at most
    /// one issue per configured use, once [`Self::collectors`] have run.
    pub fn issues(&self) -> Vec<Arc<dyn Collector>> {
        self.failures.iter().filter_map(Failures::report).collect() // bounded: as `failures`.
    }
}

fn quad(subject: &NamedNode, predicate: &str, object: impl Into<Term>) -> Quad {
    Quad::new(
        subject.clone(),
        NamedNode::new_unchecked(predicate),
        object,
        GraphName::DefaultGraph,
    )
}

fn integer(value: usize) -> oxrdf::Literal {
    oxrdf::Literal::new_typed_literal(
        value.to_string(),
        NamedNode::new_unchecked(XSD_INTEGER),
    )
}

/// Bound and normalize a public display string from a person API.
fn display_text(value: &str, field: &str) -> Result<Option<String>> {
    // bounded: words of one API field, itself within the response limit.
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if value.is_empty() {
        return Ok(None);
    }
    ensure!(
        value.chars().count() <= 256 && !value.chars().any(char::is_control),
        "{field} exceeds 256 characters or contains control characters"
    );
    Ok(Some(value))
}
