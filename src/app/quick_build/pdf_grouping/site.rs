//! The grouped PDFs of one site: decided from its ready specifications,
//! rendered before the specifications that link them, and recorded as RDF.
use {
    super::{
        edition::{GroupEdition, failure},
        plan::{Candidate, PdfPlan},
    },
    crate::app::quick_build::{
        ontology_home::{OntologyHome, Readiness},
        ontology_specs::HostSite,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::{Dataset, Stage},
        site_issue::{IssueRecorder, SiteIssue},
        stable_route::PdfRoute,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_known_vocabularies::Registry,
    oxrdf::{NamedNode, Term},
};

const PROCESSOR: &str = "urn:grapharch:pdf-groups";

/// The grouped PDFs of one site.
pub(in crate::app::quick_build) struct SitePdfs {
    // bounded: one per discovered ontology, within the model index budget.
    candidates: Vec<Candidate>,
    /// The index in the site's ontologies of each candidate.
    homes:      Vec<usize>,
    plan:       PdfPlan,
    // bounded: one per group.
    issues:     Vec<SiteIssue>,
}

impl SitePdfs {
    /// Group the ontologies whose specification is generated, unless the
    /// site publishes no PDF.
    pub(in crate::app::quick_build) async fn decide(
        ontologies: &[OntologyHome],
        site: HostSite<'_>,
    ) -> Result<Self> {
        let registry = Registry::shipped().await?;
        let mut candidates = Vec::new();
        let mut homes = Vec::new();
        for (index, home) in ontologies.iter().enumerate() {
            if !matches!(home.readiness, Readiness::Ready(_)) {
                continue;
            }
            candidates.push(Candidate {
                ontology:  home.ontology.clone(),
                terms:     defined_terms(home).await?,
                placement: registry.placement(&home.ontology)?,
            });
            homes.push(index);
        }
        let plan = if site.disabled.pdf() {
            PdfPlan::default()
        } else {
            PdfPlan::decide(site.pdf, &candidates)
        };
        Ok(Self { candidates, homes, plan, issues: Vec::new() })
    }

    /// The grouped PDF that publishes ontology `index` of the site, if any.
    pub(in crate::app::quick_build) fn group_route(
        &self,
        index: usize,
    ) -> Option<PdfRoute> {
        let candidate = self.homes.iter().position(|home| *home == index)?;
        self.plan.group_of(candidate).map(|group| group.route())
    }

    /// Render every grouped PDF. A group that fails to render is reported
    /// and dropped, so its ontologies keep PDFs of their own.
    pub(in crate::app::quick_build) async fn render(
        &mut self,
        site_project: &str,
        writer: &GraphWriter,
        ontologies: &[OntologyHome],
        site: HostSite<'_>,
    ) -> Result<()> {
        let mut failed = Vec::new();
        let mut issues = Vec::new();
        for (position, group) in self.plan.groups.iter().enumerate() {
            let homes = group
                .members
                .iter()
                .filter_map(|&member| {
                    let home = &ontologies[self.homes[member]];
                    match &home.readiness {
                        Readiness::Ready(metadata) => Some((home, metadata)),
                        _ => None,
                    }
                })
                .collect(); // bounded: the group's members.
            let edition = GroupEdition { group, homes, site };
            if let Err(error) = edition.publish(site_project, writer).await {
                tracing::warn!(
                    code = "pdf-group-failed",
                    group = group.slug.as_str(),
                    "the grouped PDF could not be rendered; its ontologies \
                     keep PDFs of their own: {error:#}"
                );
                failed.push(position);
                issues.push(SiteIssue::GroupedPdfFailed {
                    group:  group.route().as_str().to_owned(),
                    reason: failure(&error),
                });
            }
        }
        for position in failed.into_iter().rev() {
            self.plan.groups.remove(position);
        }
        self.issues = issues;
        Ok(())
    }

    /// Record the grouping, and each group that failed, in the website's
    /// graph.
    pub(in crate::app::quick_build) async fn record(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
    ) -> Result<()> {
        let issues: Vec<_> = self
            .issues
            .iter()
            .map(|issue| (issue.clone(), project.clone()))
            .collect(); // bounded: one per group.
        SiteIssue::record(
            IssueRecorder::GroupedPdfs,
            &issues,
            dataset,
            writer,
            project.as_str(),
        )
        .await?;
        if self.plan.groups.is_empty() {
            return Ok(());
        }
        let snapshot = dataset.snapshot_for(project.as_str()).await?;
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                snapshot.as_str(),
                Stage::Document,
            )
            .await?;
        let result: Result<()> = async {
            for group in &self.plan.groups {
                for quad in group.quads(project.as_str(), &self.candidates) {
                    stream.write(quad).await?;
                }
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

/// The classes and properties `home`'s files define for its ontology,
/// which estimates the size of its PDF.
async fn defined_terms(home: &OntologyHome) -> Result<usize> {
    let mut total = count(&home.view, &home.ontology).await?;
    for member in home.members.iter().filter(|member| !member.declares) {
        total += count(&member.view, &home.ontology).await?;
    }
    Ok(total)
}

async fn count(view: &RevisionView, ontology: &NamedNode) -> Result<usize> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT (COUNT(DISTINCT ?subject) AS ?n) WHERE {{ VALUES ?kind {{ \
             <http://www.w3.org/2002/07/owl#Class> \
             <http://www.w3.org/2002/07/owl#ObjectProperty> \
             <http://www.w3.org/2002/07/owl#DatatypeProperty> }} {} \
             FILTER(isIRI(?subject)) }}",
            view.pattern(
                &format!(
                    "?subject a ?kind ; \
                     <http://www.w3.org/2000/01/rdf-schema#isDefinedBy> \
                     {ontology}"
                ),
                0
            )
        ))
        .await?;
    match rows.next().await?.as_ref().map(|row| &row["n"]) {
        Some(Term::Literal(n)) => Ok(n.value().parse()?),
        _ => Ok(0),
    }
}
