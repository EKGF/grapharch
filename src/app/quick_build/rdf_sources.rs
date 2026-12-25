//! What each collected RDF file contributes first: its named terms and
//! instances, the files that already document its other subjects, and the
//! model it declares.
use {
    super::{
        discover::Inventory,
        rdf_models::ModelKind,
        subject_bound::SubjectBound,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::{Dataset, identity},
        source_file::SourceFile,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

/// Namespaces whose classes make a subject a vocabulary term, not an
/// instance.
const VOCABULARY_NAMESPACES: [&str; 5] = [
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
    "http://www.w3.org/2000/01/rdf-schema#",
    "http://www.w3.org/2002/07/owl#",
    "http://www.w3.org/2004/02/skos/core#",
    "http://www.w3.org/ns/shacl#",
];
const NAMED_INDIVIDUAL: &str = "http://www.w3.org/2002/07/owl#NamedIndividual";

/// One collected RDF file.
pub(super) struct RdfSource {
    pub(super) file:      SourceFile,
    pub(super) relative:  String,
    pub(super) view:      RevisionView,
    /// Classes, properties, concepts, shapes and other vocabulary terms
    /// first documented by this file.
    pub(super) terms:     Vec<NamedNode>,
    /// Instances of other classes first documented by this file.
    pub(super) instances: Vec<NamedNode>,
    /// Files that already document this file's other subjects.
    pub(super) aliases:   BTreeSet<String>,
    pub(super) model:     Option<(ModelKind, Option<NamedNode>)>,
    /// Whether this file's page is the site's home page.
    pub(super) home_page: bool,
}

/// The RDF files of a build, and how many subjects the subject bound left
/// undocumented.
pub(super) struct RdfSources {
    pub(super) sources: Vec<RdfSource>,
    pub(super) omitted: usize,
}

impl RdfSource {
    /// Every RDF file of the inventory, in path order; the first one with
    /// subjects of its own is the home page when no other page is. Subjects
    /// beyond `bound` are counted, not documented.
    pub(super) async fn read_all(
        dataset: &Dataset,
        project: &NamedNode,
        inventory: &Inventory,
        mut has_home: bool,
        bound: SubjectBound,
    ) -> Result<RdfSources> {
        let mut sources = Vec::new(); // bounded: the discovery source budget.
        let mut omitted = 0_usize;
        // One IRI per documented subject, with the file documenting it: the
        // index the pages link through. Bounded by the subject bound when
        // one is set; otherwise by the collected vocabulary's subjects.
        let mut documented: BTreeMap<NamedNode, String> = BTreeMap::new();
        for path in inventory
            .files
            .iter()
            .filter(|path| super::discover::rdf(path))
        {
            let relative =
                grapharch_core::page::source_path(&inventory.root, path)?;
            let collector =
                identity("quick-source", &[project.as_str(), &relative]);
            let view = RevisionView::new(
                dataset.clone(),
                dataset
                    .snapshot_for_processor(
                        project.as_str(),
                        collector.as_str(),
                    )
                    .await?,
            );
            let mut source = Self {
                file: inventory.names.file(path),
                relative: relative.clone(),
                view,
                terms: Vec::new(),
                instances: Vec::new(),
                aliases: BTreeSet::new(),
                model: None,
                home_page: false,
            };
            for (subject, term) in source.subjects().await? {
                if let Some(owner) = documented.get(&subject) {
                    source.aliases.insert(owner.clone());
                    continue;
                }
                if !bound.admits(documented.len()) {
                    omitted += 1;
                    continue;
                }
                documented.insert(subject.clone(), relative.clone());
                if term {
                    source.terms.push(subject);
                } else {
                    source.instances.push(subject);
                }
            }
            if source.has_subjects() {
                let model = ModelKind::of(&source.view).await?;
                // An ontology stays in Data even when it is the only source.
                if has_home ||
                    matches!(model, Some((ModelKind::Ontology, Some(_))))
                {
                    source.model = model;
                } else {
                    has_home = true;
                    source.home_page = true;
                }
            }
            sources.push(source);
        }
        Ok(RdfSources { sources, omitted })
    }

    /// The file's named typed subjects, each marked a vocabulary term or an
    /// instance.
    async fn subjects(&self) -> Result<Vec<(NamedNode, bool)>> {
        let mut rows = self
            .view
            .dataset()
            .select(format!(
                "SELECT ?s ?kind WHERE {{ {} FILTER(isIRI(?s) && \
                 !STRSTARTS(STR(?s), \"urn:grapharch:\")) }} ORDER BY ?s",
                self.view.contribution_pattern("?s a ?kind", 0)
            ))
            .await?;
        // One entry per named typed subject of this file.
        let mut subjects: Vec<(NamedNode, bool)> = Vec::new();
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(subject) = &row["s"] else {
                continue
            };
            let term = matches!(
                &row["kind"],
                Term::NamedNode(kind) if kind.as_str() != NAMED_INDIVIDUAL &&
                    VOCABULARY_NAMESPACES
                        .iter()
                        .any(|namespace| kind.as_str().starts_with(namespace))
            );
            match subjects.last_mut() {
                Some((last, known)) if last == subject => *known |= term,
                _ => subjects.push((subject.clone(), term)),
            }
        }
        Ok(subjects)
    }

    /// The subjects the file documents, in the order of its page.
    pub(super) fn documented(&self) -> impl Iterator<Item = &NamedNode> {
        self.terms.iter().chain(&self.instances)
    }

    /// Whether the file documents subjects of its own.
    pub(super) fn has_subjects(&self) -> bool {
        !self.terms.is_empty() || !self.instances.is_empty()
    }

    /// Whether the file has a page: subjects of its own, or a list of the
    /// files that document them.
    pub(super) fn has_page(&self) -> bool {
        self.has_subjects() || !self.aliases.is_empty()
    }

    /// The file's page.
    pub(super) fn page(&self, project: &NamedNode) -> NamedNode {
        if self.has_subjects() {
            identity("quick-rdf-page", &[
                project.as_str(),
                &self.relative,
            ])
        } else {
            identity("quick-rdf-alias", &[
                project.as_str(),
                &self.relative,
            ])
        }
    }
}
