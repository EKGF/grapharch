//! Writing the Datasets pages as one generated contribution.
use {
    super::{
        catalog::{Catalog, Distribution},
        markdown::{self, Listing},
        route::INDEX_ROUTE,
        use_cases::UseCaseDataset,
    },
    crate::{file_homes::FileHomes, file_labels::FileLabels},
    anyhow::{Result, bail, ensure},
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::{Dataset, Stage, identity},
        distribution_kind::DistributionKind,
        documentor::Documentor,
        namespace::{RDF_TYPE, term},
        source_link::SourceLinks,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_documentor_support::generated_topic::GeneratedTopics,
    oxrdf::{GraphName, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet},
};

const PROCESSOR: &str = "urn:grapharch:datasets-documentor";
const DCT: &str = "http://purl.org/dc/terms/";
/// The distribution section follows every topic of a page it joins.
const HOMED_ORDER: u32 = 1_000_000;

/// Document every collected distribution, or nothing when there is none:
/// one page per file homed in Datasets, and the distribution metadata of
/// every other file on its home page.
pub struct DatasetPagesDocumentor<'a> {
    dataset:   &'a Dataset,
    pages:     &'a dyn GeneratedMarkdown,
    project:   &'a str,
    /// Whether the website shows the Use cases chapter, which then
    /// documents the use case files instead of Datasets.
    use_cases: bool,
}

impl<'a> DatasetPagesDocumentor<'a> {
    /// Document `project` from what `dataset` holds, writing pages with
    /// `pages`. `use_cases` says whether the website shows the Use cases
    /// chapter.
    pub fn new(
        dataset: &'a Dataset,
        pages: &'a dyn GeneratedMarkdown,
        project: &'a str,
        use_cases: bool,
    ) -> Self {
        Self { dataset, pages, project, use_cases }
    }
}

#[async_trait]
impl Documentor for DatasetPagesDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project, use_cases: chapter } = *self;
        let snapshot = dataset.snapshot_collected_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let catalog = Catalog::read(&view, project).await?;
        let use_cases = UseCaseDataset::read(&view, project).await?;
        let placed = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project).await?,
        );
        let homes = FileHomes::read(&placed).await?;
        let labels = FileLabels::read(&view, homes.datasets()).await?;
        let links =
            SourceLinks::read_from_root(&view, &NamedNode::new(project)?)
                .await?;
        let prefixes = grapharch_documentor_support::namespace_bindings::NamespaceBindings::well_known()
        .read_declarations(dataset, &view)
        .await?
        .into_map();
        // bounded: one entry per distribution.
        let mut entries = Vec::new();
        let mut targets = BTreeMap::new();
        let mut members = BTreeSet::new(); // bounded: as `entries`.
        for distribution in catalog.distributions.values() {
            let Some(home) = homes.get(&distribution.path) else {
                bail!("{} has no recorded home", distribution.path)
            };
            let own = identity("dataset-page", &[
                project,
                distribution.iri.as_str(),
            ]);
            let homed = home.page != own;
            let target = if homed {
                placed.text(&home.page, "sourcePath").await?
            } else {
                format!("{}index.md", distribution.route)
            };
            targets.insert(distribution.path.clone(), target);
            if home.is_datasets() {
                // Another documentor homes only RDF files in Datasets, and
                // places each beneath the page of that kind.
                ensure!(
                    !homed || distribution.kind == DistributionKind::RdfData,
                    "{} has a page in Datasets that is not its \
                     distribution's, and is not RDF data",
                    distribution.path
                );
                members.insert(distribution.path.clone());
            }
            entries.push(Entry {
                distribution,
                page: home.page.clone(),
                homed,
                body: if homed &&
                    placed
                        .optional(&home.page, "specificationRoute")
                        .await?
                        .is_some()
                {
                    String::new()
                } else {
                    markdown::detail(
                        distribution,
                        links.as_ref(),
                        &prefixes,
                        homed,
                    )?
                },
            });
        }
        // Files homed in Datasets by another collector, as a file whose
        // ontology another file documents, have a page but no distribution.
        let mut undistributed = Vec::new(); // bounded: MAX_FILES.
        for path in homes.datasets() {
            if catalog.distributions.contains_key(path) {
                continue;
            }
            let Some(home) = homes.get(path) else {
                bail!("{path} has no recorded home")
            };
            let source = placed.text(&home.page, "sourcePath").await?;
            undistributed.push((path.to_owned(), source));
        }
        let listing = Listing {
            catalog:       &catalog,
            targets:       &targets,
            members:       &members,
            undistributed: &undistributed,
        };
        // The Use cases chapter documents the use case files: Datasets then
        // only says where their list is.
        let (row, elsewhere) = match &use_cases {
            Some(dataset) if chapter => (None, Some(dataset)),
            other => (other.as_ref(), None),
        };
        let listed =
            entries.len() + undistributed.len() + usize::from(row.is_some());
        let index_body = if listed == 0 {
            None
        } else {
            Some(listing.index(row, elsewhere.is_some())?)
        };
        // bounded: one page per kind.
        let groups = listing
            .kinds()
            .into_iter()
            .map(|kind| Ok((kind, listing.group(kind)?)))
            .collect::<Result<Vec<_>>>()?;
        let entry = row.is_some();
        let use_cases = use_cases
            .map(|dataset| {
                Ok::<_, anyhow::Error>(UseCasePage {
                    dataset: dataset.iri.clone(),
                    body: dataset.page(links.as_ref(), listed > 0)?,
                    entry,
                })
            })
            .transpose()?;
        let mut hash = Sha256::new();
        for body in index_body
            .iter()
            .chain(entries.iter().map(|entry| &entry.body))
            .chain(use_cases.iter().map(|page| &page.body))
            .chain(groups.iter().map(|(_, body)| body))
        {
            hash.update((body.len() as u64).to_le_bytes());
            hash.update(body.as_bytes());
        }
        let revision = format!(
            "datasets-v4:{entry}:{}",
            hex::encode(hash.finalize())
        );
        let mut stream = writer
            .begin_stage(
                project,
                PROCESSOR,
                project,
                &revision,
                Stage::Document,
            )
            .await?;
        if let Err(error) = write(
            &mut stream,
            &SectionPages { markdown: pages, project, revision: &revision },
            &snapshot,
            &labels,
            index_body,
            Section { listed, entries, use_cases, groups },
        )
        .await
        {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

/// What the section holds besides its index page.
struct Section<'a> {
    /// How many files the index lists.
    listed:    usize,
    entries:   Vec<Entry<'a>>,
    use_cases: Option<UseCasePage>,
    /// The body of the page of each kind that has a page in Datasets.
    groups:    Vec<(DistributionKind, String)>,
}

/// The page that lists the files of the use case dataset.
struct UseCasePage {
    dataset: NamedNode,
    body:    String,
    /// Whether the page is an entry of Datasets. It is a page of the Use
    /// cases chapter when that chapter documents the files.
    entry:   bool,
}

/// One distribution and where its metadata goes.
struct Entry<'a> {
    distribution: &'a Distribution,
    page:         NamedNode,
    /// Whether another documentor's page is the file's home.
    homed:        bool,
    body:         String,
}

async fn write(
    stream: &mut ContributionStream,
    pages: &SectionPages<'_>,
    snapshot: &NamedNode,
    labels: &FileLabels,
    index_body: Option<String>,
    Section { listed, entries, use_cases, groups }: Section<'_>,
) -> Result<()> {
    let project = pages.project;
    let index = identity("datasets-index", &[project]);
    if let Some(UseCasePage { dataset, body, entry }) = use_cases {
        let id = identity("dataset-page", &[project, dataset.as_str()]);
        pages
            .page(
                stream,
                &id,
                UseCaseDataset::TITLE,
                &UseCaseDataset::route(),
                body,
            )
            .await?;
        // An entry of Datasets is beneath its index, which then exists.
        // bounded: two facts.
        let placement: Vec<(NamedNode, Term)> = if entry {
            vec![
                (term("section"), term("DatasetsSection").into()),
                (term("parentTopic"), index.clone().into()),
            ]
        } else {
            vec![(term("chapter"), term("UseCasesChapter").into())]
        };
        for (predicate, object) in placement.into_iter().chain([
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("DatasetPage").into(),
            ),
            // A list of files is for the website, not for the PDF.
            (
                term("websiteOnly"),
                oxrdf::Literal::from(true).into(),
            ),
            (
                NamedNode::new_unchecked(format!("{DCT}subject")),
                dataset.into(),
            ),
        ]) {
            fact(stream, &id, predicate, object).await?;
        }
    }
    let Some(index_body) = index_body else {
        return Ok(())
    };
    pages
        .write(
            stream,
            &index,
            "Datasets",
            INDEX_ROUTE,
            index_body,
        )
        .await?;
    fact(
        stream,
        &index,
        NamedNode::new_unchecked(RDF_TYPE),
        term("SectionIndexPage").into(),
    )
    .await?;
    // The landing page counts every listed file, not only those with a page
    // here.
    fact(
        stream,
        &index,
        term("listedEntries"),
        oxrdf::Literal::from(listed as u32).into(),
    )
    .await?;
    for (kind, body) in groups {
        let id = kind.page(project);
        pages
            .write(stream, &id, kind.label(), &kind.route(), body)
            .await?;
        for (predicate, object) in [
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("SectionGroupPage").into(),
            ),
            (term("parentTopic"), index.clone().into()),
        ] {
            fact(stream, &id, predicate, object).await?;
        }
    }
    let topics =
        GeneratedTopics::begin(stream, project, PROCESSOR, project, snapshot)
            .await?;
    for entry in entries {
        let distribution = entry.distribution;
        let id = entry.page;
        if entry.homed {
            if !entry.body.is_empty() {
                topics
                    .add(
                        stream,
                        &id,
                        distribution.path.as_str(),
                        &entry.body,
                        HOMED_ORDER,
                    )
                    .await?;
            }
        } else {
            pages
                .write(
                    stream,
                    &id,
                    labels.label(&distribution.path),
                    &distribution.route,
                    entry.body,
                )
                .await?;
            for (predicate, object) in [
                (
                    term("navigationHint"),
                    oxrdf::Literal::new_simple_literal(&distribution.path)
                        .into(),
                ),
                (
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("DatasetPage").into(),
                ),
                (
                    term("parentTopic"),
                    distribution.kind.page(project).into(),
                ),
            ] {
                fact(stream, &id, predicate, object).await?;
            }
        }
        fact(
            stream,
            &id,
            NamedNode::new_unchecked(format!("{DCT}subject")),
            distribution.iri.clone().into(),
        )
        .await?;
        if let Some(modified) = &distribution.modified {
            fact(
                stream,
                &distribution.iri,
                NamedNode::new_unchecked(format!("{DCT}modified")),
                modified.clone(),
            )
            .await?;
        }
    }
    Ok(())
}

/// Generated Markdown pages of this section's one contribution.
struct SectionPages<'a> {
    markdown: &'a dyn GeneratedMarkdown,
    project:  &'a str,
    revision: &'a str,
}

impl SectionPages<'_> {
    /// Write a page of the Datasets section.
    async fn write(
        &self,
        stream: &mut ContributionStream,
        id: &NamedNode,
        title: &str,
        route: &str,
        body: String,
    ) -> Result<()> {
        self.page(stream, id, title, route, body).await?;
        fact(
            stream,
            id,
            term("section"),
            term("DatasetsSection").into(),
        )
        .await
    }

    /// Write a page that the caller places.
    async fn page(
        &self,
        stream: &mut ContributionStream,
        id: &NamedNode,
        title: &str,
        route: &str,
        body: String,
    ) -> Result<()> {
        self.markdown
            .page(self.project, PROCESSOR, GeneratedPage {
                source: id.as_str(),
                id,
                path: &format!("{route}index.md"),
                title,
                route,
                body,
                revision: self.revision.to_owned(),
            })?
            .produce(stream)
            .await?;
        Ok(())
    }
}

async fn fact(
    stream: &mut ContributionStream,
    subject: &NamedNode,
    predicate: NamedNode,
    object: Term,
) -> Result<()> {
    stream
        .write(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ))
        .await
}
