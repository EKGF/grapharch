//! Stating the decided packages, and what is wrong, as one generated
//! contribution.
use {
    super::{
        findings::Finding,
        plan::{Facts, Plan},
        read::{MAX_ROWS, SourceRoot},
    },
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        dataset::{Dataset, Stage},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        documentor::Documentor,
        package::PROCESSOR,
        use_cases::dataset_iri,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// Most issues of one kind that are listed; the rest are counted.
const MAX_LISTED: usize = 50;

/// Decide what is in each package of the use cases of a project, and state
/// it. A project without use cases states nothing.
pub struct PackagesDocumentor<'a> {
    dataset: &'a Dataset,
    project: &'a str,
}

impl<'a> PackagesDocumentor<'a> {
    /// Decide the packages of the use cases of `project`.
    pub fn new(dataset: &'a Dataset, project: &'a str) -> Self {
        Self { dataset, project }
    }
}

#[async_trait]
impl Documentor for PackagesDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, project } = *self;
        let snapshot = dataset.snapshot_collected_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        if !view
            .has_type(&dataset_iri(project), "UseCaseDataset")
            .await?
        {
            return Ok(());
        }
        let project = NamedNode::new(project)?;
        let read = Facts::read(&view, &project).await?;
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                &format!("packages-v1:{snapshot}"),
                Stage::Document,
            )
            .await?;
        let written = match &read {
            Some((facts, root)) => {
                Report { facts, root, project: &project }
                    .write(&mut stream, &facts.plan())
                    .await
            },
            None => {
                observer(&project)
                    .contribute(
                        &mut stream,
                        &project,
                        Finding::NotDecided { limit: MAX_ROWS }
                            .diagnostic(&project, None),
                    )
                    .await
            },
        };
        if let Err(error) = written {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

fn observer(project: &NamedNode) -> Observer<'_> {
    Observer {
        project:   project.as_str(),
        processor: PROCESSOR,
        source:    project.as_str(),
    }
}

/// What is stated of one decision.
struct Report<'a> {
    facts:   &'a Facts,
    root:    &'a SourceRoot,
    project: &'a NamedNode,
}

impl Report<'_> {
    async fn write(
        &self,
        stream: &mut ContributionStream,
        plan: &Plan,
    ) -> Result<()> {
        plan.packages.write(stream, self.project.as_str()).await?;
        let observer = observer(self.project);
        // bounded: the kinds of finding.
        let mut found: BTreeMap<&str, (usize, Severity)> = BTreeMap::new();
        for (case, finding) in &plan.findings {
            let file = self
                .facts
                .tree
                .cases
                .get(case)
                .and_then(|case| case.file())
                .map(|file| self.root.relative(file));
            let issue = finding.diagnostic(case, file);
            let (count, _) =
                found.entry(finding.code()).or_insert((0, issue.severity));
            *count += 1;
            if *count <= MAX_LISTED {
                observer.contribute(stream, case, issue).await?;
            }
        }
        for (code, (count, severity)) in found {
            if count > MAX_LISTED {
                observer
                    .contribute(
                        stream,
                        self.project,
                        Diagnostic::new(
                            severity,
                            code,
                            format!(
                                "{} more issues of this kind are not listed",
                                count - MAX_LISTED
                            ),
                            self.project.as_str(),
                        ),
                    )
                    .await?;
            }
        }
        Ok(())
    }
}
