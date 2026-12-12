//! Whether each ontology of the Data chapter is vendored or the project's
//! own, decided against the shipped known-vocabulary registry, the forge
//! repository the build documents and the site overlay's declarations, and
//! recorded with its evidence in the website's graph. It is decided before
//! the Data pages are written: a vendored ontology is listed apart and has
//! no generated specification.
use {
    super::{
        ontology_membership::OntologyMembership,
        rdf_models::ModelKind,
        rdf_sources::RdfSource,
    },
    crate::publication::{
        core::{
            dataset::{Dataset, Stage},
            namespace::{RDF_TYPE, term},
            repository::forge::ForgeRepository,
            vendored::{
                OntologyEvidence,
                Provenance,
                ProvenanceInput,
                ProvenanceRecord,
                Registry,
                VendoredOntologies,
                VendoringOverrides,
            },
            view::RevisionView,
            writer::GraphWriter,
        },
        documentors::support::generated_topic::GeneratedTopics,
    },
    anyhow::{Result, bail},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const PROCESSOR: &str = "urn:grapharch:ontology-provenance";
const DOAP_BROWSE: &str = "http://usefulinc.com/ns/doap#browse";

/// The provenance decision of each ontology, by its declaring file.
#[derive(Default)]
pub(super) struct ProvenanceDecisions {
    // bounded: one per ontology file, within the model index budget.
    decided: Vec<(String, Provenance)>,
    /// Whether the site republishes its vendored ontologies.
    mode:    VendoredOntologies,
}

impl ProvenanceDecisions {
    /// Decide and record the provenance of the ontology each file of
    /// `sources` declares, reading its member files with it.
    pub(super) async fn decide(
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        sources: &[RdfSource],
        membership: &OntologyMembership,
    ) -> Result<Self> {
        let snapshot = dataset.snapshot_for(project.as_str()).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let overrides = match overlay(&view).await? {
            Some(profile) => VendoringOverrides::read(&view, &profile).await?,
            None => VendoringOverrides::default(),
        };
        let repository = repository(&view).await?;
        let registry = Registry::shipped()?;
        let mut decided = Vec::new();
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
            let topics = GeneratedTopics::begin(
                &mut stream,
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                &snapshot,
            )
            .await?;
            for source in sources {
                let Some((ModelKind::Ontology, Some(ontology))) = &source.model
                else {
                    continue;
                };
                if membership.parent(&source.relative).is_some() {
                    continue;
                }
                let evidence = match registry.by_ontology(ontology) {
                    Some(vocabulary) => {
                        // bounded: the ontology's own files.
                        let files: Vec<&Path> = sources
                            .iter()
                            .filter(|other| {
                                other.relative == source.relative ||
                                    membership
                                        .parent(&other.relative)
                                        .is_some_and(|parent| {
                                            parent.relative == source.relative
                                        })
                            })
                            .map(|other| other.path.as_path())
                            .collect();
                        Some(
                            OntologyEvidence::read(
                                &files, ontology, vocabulary,
                            )
                            .await?,
                        )
                    },
                    None => None,
                };
                let provenance = registry.decide(&ProvenanceInput {
                    ontology,
                    evidence: evidence.as_ref(),
                    repository: repository.as_ref(),
                    overrides: &overrides,
                })?;
                tracing::info!(
                    ontology = %ontology,
                    source = source.relative,
                    provenance = provenance.term(),
                    "{}",
                    provenance.note()
                );
                let page = source.page(project);
                let record = ProvenanceRecord {
                    page: &page,
                    ontology,
                    provenance: &provenance,
                    hash: evidence.as_ref().map(|evidence| &evidence.hash),
                };
                for quad in record.quads() {
                    stream.write(quad).await?;
                }
                // A republished copy's notice opens its ontology summary.
                if !overrides.mode().publishes() &&
                    let Some(listing) = provenance.listing()
                {
                    topics
                        .add(
                            &mut stream,
                            &page,
                            "vendored-ontology",
                            &listing
                                .markdown(&provenance.note(), overrides.mode()),
                            0,
                        )
                        .await?;
                }
                decided.push((source.relative.clone(), provenance));
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
        Ok(Self { decided, mode: overrides.mode() })
    }

    /// The decision about the ontology `relative` declares, if any.
    pub(super) fn of(&self, relative: &str) -> Option<&Provenance> {
        self.decided
            .iter()
            .find(|(decided, _)| decided == relative)
            .map(|(_, provenance)| provenance)
    }

    /// The files of the vendored ontologies: each declaring file and its
    /// member files.
    pub(super) fn vendored_files<'a>(
        &self,
        sources: &'a [RdfSource],
        membership: &OntologyMembership,
    ) -> Vec<&'a str> {
        sources
            .iter()
            .filter(|source| {
                self.vendored(&source.relative) ||
                    membership.parent(&source.relative).is_some_and(
                        |parent| self.vendored(&parent.relative),
                    )
            })
            .map(|source| source.relative.as_str())
            .collect()
    }

    /// Whether the site republishes its vendored ontologies.
    pub(super) fn publishes(&self) -> bool { self.mode.publishes() }

    /// Whether the ontology `relative` declares is vendored.
    pub(super) fn vendored(&self, relative: &str) -> bool {
        self.of(relative).is_some_and(Provenance::is_vendored)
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
