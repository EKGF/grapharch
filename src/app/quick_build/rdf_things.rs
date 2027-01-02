//! The pages of the things that a website's RDF files describe: which files
//! give them, and how many the website has room for.
use {
    anyhow::Result,
    grapharch_core::{
        dataset::Dataset,
        limits::{
            CODE_MAX_PAGES,
            OBJECT_MAX_PAGES,
            OTHER_MAX_PAGES,
            WEBSITE_MAX_PAGES,
        },
        namespace::term,
        publication_capacity::PublicationCapacity,
        view::RevisionView,
    },
    grapharch_documentors_rdf::RdfSource,
    grapharch_documentors_things::{Candidate, Sources, ThingPages},
    grapharch_documentors_use_cases::ClassesWithPages,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Room for the pages of data elements when there are no use cases.
const DATA_ELEMENT_PAGES: usize = 1024;

/// What decides which things of one website have pages.
pub(super) struct RdfThings<'a> {
    pub(super) dataset:  &'a Dataset,
    pub(super) project:  &'a NamedNode,
    /// Everything that documentors read.
    pub(super) view:     &'a RevisionView,
    // bounded: the prefixes of the source files.
    pub(super) prefixes: &'a BTreeMap<String, String>,
    pub(super) capacity: PublicationCapacity,
}

impl RdfThings<'_> {
    /// Plan the pages of the instances that `sources` document: not of those
    /// that they leave to another document.
    pub(super) async fn plan(
        &self,
        sources: &[RdfSource],
    ) -> Result<ThingPages> {
        let candidates = Self::candidates(sources);
        if candidates.is_empty() {
            return Ok(ThingPages::default());
        }
        let collected = RevisionView::new(
            self.dataset.clone(),
            self.dataset
                .snapshot_collected_for(self.project.as_str())
                .await?,
        );
        let elsewhere =
            ClassesWithPages::read(self.view, self.project.as_str()).await?;
        let room = self
            .room(&collected, sources.len(), elsewhere.use_cases)
            .await?;
        ThingPages::plan(
            Sources {
                view:      self.view,
                collected: &collected,
                project:   self.project,
                prefixes:  self.prefixes,
                elsewhere: &elsewhere.classes,
            },
            candidates,
            room,
        )
        .await
    }

    /// The instances, with every file that describes them.
    fn candidates(sources: &[RdfSource]) -> Vec<Candidate> {
        // bounded: the instances of the RDF files.
        let mut files: BTreeMap<&NamedNode, Vec<String>> = sources
            .iter()
            .flat_map(|source| &source.instances)
            .map(|instance| (instance, Vec::new()))
            .collect();
        for source in sources {
            // A resource is a term in one file and an instance in another,
            // and a specification may have the term.
            for subject in source
                .all_instances()
                .chain(&source.terms)
                .chain(&source.elsewhere)
            {
                if let Some(files) = files.get_mut(subject) {
                    files.push(source.relative.clone());
                }
            }
        }
        files
            .into_iter()
            .map(|(iri, files)| Candidate { iri: iri.clone(), files })
            .collect()
    }

    /// The pages that the website has room for beside those of the authors
    /// and of the other documentors, most of which come later.
    async fn room(
        &self,
        collected: &RevisionView,
        files: usize,
        use_cases: bool,
    ) -> Result<usize> {
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT (COUNT(DISTINCT ?page) AS ?count) WHERE {{ {} }}",
                collected.pattern(&format!("?page a {}", term("Page")), 0)
            ))
            .await?;
        let authored =
            match rows.next().await?.as_ref().map(|row| &row["count"]) {
                Some(Term::Literal(count)) => count.value().parse::<usize>()?,
                _ => 0,
            };
        let code =
            if grapharch_documentors_pages::code::available(self.view).await? {
                CODE_MAX_PAGES
            } else {
                0
            };
        let objects = if use_cases {
            OBJECT_MAX_PAGES
        } else {
            DATA_ELEMENT_PAGES
        };
        Ok(WEBSITE_MAX_PAGES
            .saturating_sub(authored + files + code + objects + OTHER_MAX_PAGES)
            .min(self.capacity.thing_pages))
    }
}
