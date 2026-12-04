//! Whether each ontology of the Data section is vendored or the project's
//! own, decided against the shipped known-vocabulary registry, the forge
//! repository the build documents and the site overlay's declarations, and
//! recorded with its evidence in the website's graph.
use {
    super::ontology_home::OntologyHome,
    crate::publication::{
        RDF_TYPE,
        dataset::{Dataset, Stage},
        repository::forge::ForgeRepository,
        term,
        vendored::{
            OntologyEvidence,
            ProvenanceInput,
            ProvenanceRecord,
            Registry,
            VendoringOverrides,
        },
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, bail},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const PROCESSOR: &str = "urn:grapharch:ontology-provenance";
const DOAP_BROWSE: &str = "http://usefulinc.com/ns/doap#browse";

/// The provenance decisions of a build's ontologies.
pub(crate) struct ProvenanceDecisions;

impl ProvenanceDecisions {
    /// Decide and record the provenance of every ontology in `homes`.
    pub(super) async fn decide(
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        homes: &[OntologyHome],
    ) -> Result<()> {
        let snapshot = dataset.snapshot_for(project.as_str()).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let overrides = match overlay(&view).await? {
            Some(profile) => VendoringOverrides::read(&view, &profile).await?,
            None => VendoringOverrides::default(),
        };
        let repository = repository(&view).await?;
        let registry = Registry::shipped()?;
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
            for home in homes {
                let evidence = match registry.by_ontology(&home.ontology) {
                    Some(vocabulary) => {
                        let files: Vec<&Path> =
                            std::iter::once(home.path.as_path())
                                .chain(
                                    home.members
                                        .iter()
                                        .map(|member| member.path.as_path()),
                                )
                                .collect();
                        Some(
                            OntologyEvidence::read(
                                &files,
                                &home.ontology,
                                vocabulary,
                            )
                            .await?,
                        )
                    },
                    None => None,
                };
                let provenance = registry.decide(&ProvenanceInput {
                    ontology:   &home.ontology,
                    evidence:   evidence.as_ref(),
                    repository: repository.as_ref(),
                    overrides:  &overrides,
                })?;
                tracing::info!(
                    ontology = %home.ontology,
                    source = home.relative,
                    provenance = provenance.term(),
                    "{}",
                    provenance.note()
                );
                let record = ProvenanceRecord {
                    page:       &home.page,
                    ontology:   &home.ontology,
                    provenance: &provenance,
                    hash:       evidence
                        .as_ref()
                        .map(|evidence| &evidence.hash),
                };
                for quad in record.quads() {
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
        stream.complete().await?;
        Ok(())
    }
}

/// The site overlay, if the build has one.
async fn overlay(view: &RevisionView) -> Result<Option<NamedNode>> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?overlay WHERE {{ {} }} ORDER BY ?overlay LIMIT 2",
            view.pattern(
                &format!("?overlay <{RDF_TYPE}> {}", term("SiteOverlay")),
                0
            )
        ))
        .await?;
    let first = match rows.next().await? {
        None => return Ok(None),
        Some(row) => {
            match &row["overlay"] {
                Term::NamedNode(overlay) => overlay.clone(),
                other => bail!("a site overlay must be an IRI, not {other}"),
            }
        },
    };
    if rows.next().await?.is_some() {
        bail!("the build has more than one ga:SiteOverlay");
    }
    Ok(Some(first))
}

/// The forge repository repository discovery found for the build.
async fn repository(view: &RevisionView) -> Result<Option<ForgeRepository>> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?url WHERE {{ {} }} ORDER BY ?url LIMIT 2",
            view.pattern(&format!("?repository <{DOAP_BROWSE}> ?url"), 0)
        ))
        .await?;
    let Some(row) = rows.next().await? else {
        return Ok(None)
    };
    let Term::NamedNode(url) = &row["url"] else {
        bail!("doap:browse must be an IRI")
    };
    if rows.next().await?.is_some() {
        bail!("repository discovery recorded more than one forge repository");
    }
    ForgeRepository::from_remote(url.as_str())
}
