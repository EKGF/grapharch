//! The specifications of the ontologies a zero-configuration build
//! discovers. Each is documented and rendered in its own graph from the
//! ontology's source file alone, then retained beneath the ontology's page,
//! so the specification and the website come from one build without either
//! replacing the other's contributions.
use {
    super::{
        data_chapter::ConfiguredSpecifications,
        graph_source::GraphSource,
        ontology_home::{
            OntologyHome,
            PUBLICATION_STATUS,
            Readiness,
            SpecificationMetadata,
        },
        ontology_membership::PageNote,
        ontology_summary::{OntologySummary, date},
        page_opening::PageOpening,
        pdf_grouping::{PdfPolicy, SitePdfs},
        unusable_resources::CollectedData,
    },
    crate::app::ontology_specification::{
        PdfDestination,
        SourcePolicy,
        SpecificationBuild,
    },
    anyhow::Result,
    grapharch_core::{
        Collector,
        dataset::{Dataset, Stage, identity},
        disabled_renderers::DisabledRenderers,
        namespace::{RDF_TYPE, term},
        pdf_name::{Edition, Slug},
        reference::{
            NamespaceTarget,
            NamespaceTargets,
            TermNamespace,
            TermPage,
        },
        stable_route::PdfRoute,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentor_support::generated_topic::GeneratedTopics,
    grapharch_render_engine::unofficial_copy::UnofficialCopy,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{collections::BTreeSet, sync::Arc},
};

const PROCESSOR: &str = "urn:grapharch:quick-ontology-summaries";
const DEFINITIONS: &str = "urn:grapharch:discovered-specification-definitions";
const SOURCE: &str = "urn:grapharch:discovered-specification-source";
const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT_TITLE: &str = "http://purl.org/dc/terms/title";
/// The Specs edition title of a republished vendored copy.
const REPUBLISHED_STATUS: &str = "Republished";
const AUTHORITY: &str =
    "https://ekgf.org/ontology/artifact-governance#Authority";

/// What a generated specification takes from the website it belongs to.
#[derive(Clone, Copy)]
pub(crate) struct HostSite<'a> {
    /// The site title, which names the specification's publisher.
    pub(crate) title:    &'a str,
    /// The renderers the site's overlay turns off, which the specification
    /// turns off too.
    pub(crate) disabled: DisabledRenderers,
    /// How the site groups its ontology PDFs.
    pub(crate) pdf:      PdfPolicy,
    /// Whether those PDFs are compiled now.
    pub(crate) pdfs:     grapharch_preview::Pdfs,
}

/// Summarise each discovered ontology on its page and publish the
/// specification of each that can have one.
pub(super) async fn publish(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
    site: HostSite<'_>,
    ontologies: &[OntologyHome],
    notes: &[PageNote],
    configured: &ConfiguredSpecifications,
) -> Result<()> {
    let note = |page: &NamedNode| {
        notes
            .iter()
            .find(|note| &note.page == page)
            .and_then(PageNote::markdown)
    };
    if ontologies.is_empty() &&
        notes.iter().all(|note| note.markdown().is_none())
    {
        return Ok(());
    }
    let snapshot = dataset.snapshot_for(project.as_str()).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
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
        for home in ontologies {
            let summary = OntologySummary::read(home).await?;
            let readiness = &home.readiness;
            let counts = summary.counts();
            for (predicate, value) in [
                (
                    "ontologyClassCount",
                    Literal::from(counts.classes),
                ),
                (
                    "ontologyPropertyCount",
                    Literal::from(counts.properties),
                ),
            ]
            .into_iter()
            .chain(summary.description().map(|description| {
                (
                    "ontologySummary",
                    Literal::new_simple_literal(description),
                )
            })) {
                stream
                    .write(Quad::new(
                        home.ontology.clone(),
                        term(predicate),
                        value,
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            let route = match readiness {
                Readiness::Configured(route) => route.clone(),
                _ => home.specification_route(),
            };
            let href = if matches!(readiness, Readiness::Configured(_)) {
                let source = view.text(&home.page, "route").await?;
                let edition = grapharch_core::specs::EditionRoute::try_new(
                    &format!("{route}/"),
                )?;
                let href = edition.href_from(&source);
                grapharch_documentors_pages::specs::retain_link(
                    &mut stream,
                    &home.page,
                    &href,
                )
                .await?;
                href
            } else {
                home.specification_href(&route)
            };
            if readiness.publishes() {
                stream
                    .write(Quad::new(
                        home.page.clone(),
                        term("specificationRoute"),
                        Literal::new_simple_literal(format!("{route}/")),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            let specification = match readiness {
                Readiness::Ready(_) => {
                    stream
                        .write(Quad::new(
                            home.page.clone(),
                            term("specificationReady"),
                            home.ontology.clone(),
                            GraphName::DefaultGraph,
                        ))
                        .await?;
                    // The generated specification is also an edition of
                    // the Specs chapter.
                    // A specification that publication definitions declare
                    // for this file is the one the Specs chapter lists.
                    if !configured.declares(&home.relative) {
                        for quad in specs_listing(home)? {
                            stream.write(quad).await?;
                        }
                    }
                    Ok(href.as_str())
                },
                Readiness::Configured(_) => Ok(href.as_str()),
                Readiness::Gap(gap) => {
                    tracing::warn!(
                        code = gap.code(),
                        source = home.relative,
                        "{}",
                        gap.reason()
                    );
                    stream
                        .write(Quad::new(
                            home.page.clone(),
                            term("specificationGap"),
                            Literal::new_simple_literal(gap.code()),
                            GraphName::DefaultGraph,
                        ))
                        .await?;
                    Err(gap.reason())
                },
            };
            topics
                .add_for(
                    &mut stream,
                    &home.page,
                    "ontology-summary",
                    &format!(
                        "{}{}{}",
                        // A republished copy's External notice comes first.
                        home.republished.as_ref().map_or_else(
                            String::new,
                            |republished| {
                                format!("{}\n\n", republished.notice)
                            }
                        ),
                        note(&home.page).unwrap_or_default(),
                        summary.markdown(specification)?
                    ),
                    PageOpening::Ontology.order(),
                    readiness.publishes().then_some(&home.ontology),
                )
                .await?;
        }
        // A file page that is not an ontology's own page starts with the
        // ontologies it is part of.
        for page_note in notes {
            if ontologies.iter().any(|home| home.page == page_note.page) {
                continue;
            }
            if let Some(markdown) = page_note.markdown() {
                topics
                    .add(
                        &mut stream,
                        &page_note.page,
                        "ontology-membership",
                        &markdown,
                        PageOpening::Ontology.order(),
                    )
                    .await?;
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
    let copy = UnofficialCopy::of(&view, project).await?;
    let copy = copy.as_ref();
    let term_targets = Arc::new(term_targets(ontologies).await?);
    // Grouped PDFs are rendered first: a member's specification links its
    // group's PDF only once the group has one.
    let mut pdfs = SitePdfs::decide(ontologies, site).await?;
    pdfs.render(project.as_str(), writer, ontologies, site, copy)
        .await?;
    pdfs.record(dataset, writer, project).await?;
    for (index, home) in ontologies.iter().enumerate() {
        if let Readiness::Ready(metadata) = &home.readiness {
            DiscoveredSpecification {
                home,
                metadata,
                site,
                copy,
                term_targets: &term_targets,
                group_pdf: pdfs.group_route(index),
                network: dataset.network(),
            }
            .publish(project.as_str(), writer)
            .await?;
        }
    }
    Ok(())
}

/// The Specs chapter facts of a discovered ontology's specification: one
/// `ga:PublishedSpecification` with the generated edition beneath its page.
fn specs_listing(home: &OntologyHome) -> Result<Vec<Quad>> {
    let specification =
        identity("discovered-specification", &[home.page.as_str()]);
    let edition = identity("discovered-specification-edition", &[home
        .page
        .as_str()]);
    let route = grapharch_core::specs::EditionRoute::try_new(&format!(
        "{}/",
        home.specification_route()
    ))?;
    let slug = home.slug.as_str().to_owned();
    Ok([
        (
            specification.clone(),
            rdf_type(),
            Term::from(term("PublishedSpecification")),
        ),
        (
            specification.clone(),
            term("slug"),
            Literal::new_simple_literal(&slug).into(),
        ),
        (
            specification.clone(),
            NamedNode::new_unchecked(DCT_TITLE),
            Literal::new_simple_literal(&home.title).into(),
        ),
        (
            specification.clone(),
            term("generatedSpecification"),
            Literal::from(true).into(),
        ),
        (
            specification.clone(),
            term("specifies"),
            home.ontology.clone().into(),
        ),
        (
            specification,
            term("specificationEdition"),
            edition.clone().into(),
        ),
        (
            edition.clone(),
            rdf_type(),
            term("SpecificationEdition").into(),
        ),
        (
            edition.clone(),
            NamedNode::new_unchecked(DCT_TITLE),
            Literal::new_simple_literal(
                if home.republished.is_some() {
                    REPUBLISHED_STATUS
                } else {
                    PUBLICATION_STATUS
                },
            )
            .into(),
        ),
        (
            edition,
            term("editionRoute"),
            Literal::new_simple_literal(route.as_str()).into(),
        ),
    ]
    .into_iter()
    .map(|(s, p, o)| Quad::new(s, p, o, GraphName::DefaultGraph))
    .collect()) // bounded: nine statements.
}

/// The date Git last changed `path`, as the collected page revision records.
pub(super) async fn committed(
    view: &RevisionView,
    path: &str,
) -> Result<Option<String>> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?modified WHERE {{ {} }} ORDER BY DESC(?modified) LIMIT 1",
            view.pattern(
                &format!(
                    "?revision a {} ; {} {} ; \
                     <http://purl.org/dc/terms/modified> ?modified",
                    term("PageRevision"),
                    term("sourcePath"),
                    Literal::new_simple_literal(path)
                ),
                0
            )
        ))
        .await?;
    Ok(match rows.next().await? {
        Some(row) => {
            match &row["modified"] {
                Term::Literal(value) => date(value.value()),
                _ => None,
            }
        },
        None => None,
    })
}

/// A republished vocabulary's local specification takes precedence over its
/// official specification for links across editions of this website.
async fn term_targets(ontologies: &[OntologyHome]) -> Result<NamespaceTargets> {
    let registry = grapharch_known_vocabularies::Registry::shipped().await?;
    let mut targets = NamespaceTargets::default();
    for home in ontologies {
        if home.republished.is_none() ||
            !matches!(home.readiness, Readiness::Ready(_))
        {
            continue;
        }
        let Some(vocabulary) = registry.by_ontology(&home.ontology) else {
            continue;
        };
        for namespace in &vocabulary.namespaces {
            targets.add(NamespaceTarget {
                namespace: TermNamespace::try_new(namespace)?,
                page:      TermPage::SiblingSpecification(
                    home.slug.as_str().to_owned(),
                ),
            })?;
        }
    }
    registry.add_term_targets(&mut targets)?;
    Ok(targets)
}

/// One ontology's specification, built in its own graph.
struct DiscoveredSpecification<'a> {
    home:         &'a OntologyHome,
    metadata:     &'a SpecificationMetadata,
    site:         HostSite<'a>,
    /// The work that the website is an unofficial copy of.
    copy:         Option<&'a UnofficialCopy>,
    term_targets: &'a Arc<NamespaceTargets>,
    /// The grouped PDF that covers the ontology, instead of one of its own.
    group_pdf:    Option<PdfRoute>,
    network:      &'a grapharch_core::network::Network,
}

impl DiscoveredSpecification<'_> {
    /// Build the specification and retain its files in the website's graph.
    async fn publish(
        &self,
        site: &str,
        site_writer: &GraphWriter,
    ) -> Result<()> {
        let project = identity("discovered-specification", &[
            site,
            &self.home.relative,
        ]);
        let target = identity("discovered-specification-target", &[
            project.as_str()
        ]);
        let dataset = Dataset::memory()?.with_network(self.network.clone());
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let writer = writer.identifying_like(site_writer);
        let source = NamedNode::new(SOURCE)?;
        // A republished vendored copy names its publisher, source and
        // licence instead.
        let status = match &self.home.republished {
            Some(republished) => republished.listing.republished_status(),
            None => {
                format!(
                    "GraphArch generated this document from `{}` for the {} \
                     website. It reproduces the ontology's own annotations, \
                     shows a missing label or definition as a gap, and has \
                     not been reviewed or approved.",
                    self.home.relative.replace('`', "'"),
                    self.site.title
                )
            },
        };
        let result = async {
            let mut stream = writer
                .begin(
                    project.as_str(),
                    DEFINITIONS,
                    project.as_str(),
                    &self.metadata.date,
                )
                .await?;
            for quad in self.definitions(&project, &target)? {
                stream.write(quad).await?;
            }
            stream.complete().await?;
            // The specification covers the terms of every file of the
            // ontology, not only those of the file that declares it.
            // bounded: the discovered files of one ontology.
            let files: Vec<_> = std::iter::once(&self.home.file)
                .chain(
                    self.home
                        .members
                        .iter()
                        .filter(|member| !member.declares)
                        .map(|member| &member.file),
                )
                .cloned()
                .collect();
            for file in &files {
                GraphSource::new(project.as_str(), SOURCE, file.clone())
                    .await?
                    .content()
                    .collect(&writer)
                    .await?;
            }
            CollectedData::of(
                &dataset,
                &project,
                BTreeSet::from([source.clone()]),
                None,
            )
            .leave_out_unusable(&writer)
            .await?;
            Box::pin(
                SpecificationBuild {
                    dataset:      &dataset,
                    writer:       &writer,
                    project:      project.as_str(),
                    target:       &target,
                    collector:    &source,
                    files:        &files,
                    policy:       SourcePolicy::Discovered { status: &status },
                    pdf_link:     Some(self.pdf_href()),
                    pdfs:         self.site.pdfs,
                    // The website gives the PDF a name of its own.
                    edition:      &Edition::Default,
                    term_targets: Some(self.term_targets),
                }
                .render(),
            )
            .await
        }
        .await;
        drop(writer);
        worker.await??;
        let own_pdf = self.home.pdf_route();
        result?
            .retain(
                site,
                &self.home.specification_route(),
                match &self.group_pdf {
                    // The group's PDF replaces the ontology's own.
                    Some(_) => PdfDestination::Omitted,
                    None => PdfDestination::Route(&own_pdf),
                },
                site_writer,
            )
            .await
    }

    /// The link to the PDF edition from the specification's pages: its
    /// group's PDF, else its own.
    fn pdf_href(&self) -> String {
        match &self.group_pdf {
            Some(route) => {
                let depth =
                    self.home.specification_route().matches('/').count() + 1;
                route.href(&"../".repeat(depth))
            },
            None => self.home.pdf_href(),
        }
    }

    /// The specification target's definitions: the publication metadata the
    /// ontology declares, with this website as the publishing authority.
    fn definitions(
        &self,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<Vec<Quad>> {
        let scope = identity("discovered-specification-scope", &[
            project.as_str()
        ]);
        let profile = identity("discovered-specification-profile", &[
            project.as_str()
        ]);
        let authority = identity("discovered-specification-authority", &[
            project.as_str(),
        ]);
        let text = |value: &str| Term::from(Literal::new_simple_literal(value));
        let mut facts: Vec<(&NamedNode, NamedNode, Term)> = vec![
            (project, rdf_type(), term("Project").into()),
            (project, term("target"), target.clone().into()),
            (project, term("scope"), scope.clone().into()),
            (&scope, rdf_type(), term("Scope").into()),
            (&profile, rdf_type(), term("Profile").into()),
            (target, rdf_type(), term("Target").into()),
            (
                target,
                NamedNode::new(DCT_TITLE)?,
                text(&self.home.title),
            ),
            (target, term("scope"), scope.clone().into()),
            (target, term("profile"), profile.clone().into()),
            (
                target,
                term("renderer"),
                term("SpecificationRenderer").into(),
            ),
            (
                target,
                term("documentType"),
                term("SpecificationDocument").into(),
            ),
            (
                target,
                term("slug"),
                text(self.home.file_slug().as_str()),
            ),
            (target, term("destination"), text("specification")),
            (
                target,
                term("publisher"),
                authority.clone().into(),
            ),
            (
                target,
                term("publicationStatus"),
                text(
                    if self.home.republished.is_some() {
                        REPUBLISHED_STATUS
                    } else {
                        PUBLICATION_STATUS
                    },
                ),
            ),
            (
                target,
                term("publicationDate"),
                Literal::new_typed_literal(
                    &self.metadata.date,
                    NamedNode::new("http://www.w3.org/2001/XMLSchema#date")?,
                )
                .into(),
            ),
            (
                target,
                term("thisVersion"),
                self.metadata.this_version.clone().into(),
            ),
            (
                target,
                term("latestVersion"),
                self.metadata.latest_version.clone().into(),
            ),
            (
                &authority,
                rdf_type(),
                NamedNode::new(AUTHORITY)?.into(),
            ),
            (
                &authority,
                NamedNode::new(RDFS_LABEL)?,
                text(self.site.title),
            ),
            (
                &authority,
                term("shortName"),
                text(self.site.title),
            ),
            (
                &authority,
                term("slug"),
                text(Slug::from_text(self.site.title)?.as_str()),
            ),
        ];
        let license = self.metadata.license.as_ref().or_else(|| {
            self.home
                .republished
                .as_ref()
                .and_then(|republished| republished.listing.license.as_ref())
        });
        if let Some(license) = license {
            facts.push((target, term("license"), license.clone().into()));
        }
        for renderer in self.site.disabled.renderers() {
            facts.push((&profile, term("disableRenderer"), renderer.into()));
        }
        let copy = self
            .copy
            .map(|copy| copy.statements(project))
            .unwrap_or_default();
        Ok(facts
            .into_iter()
            .map(|(subject, predicate, object)| {
                Quad::new(
                    subject.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                )
            })
            .chain(copy)
            .collect())
    }
}

fn rdf_type() -> NamedNode { NamedNode::new_unchecked(RDF_TYPE) }
