//! Data → Ontologies is grouped by ontology, not by file. An ontology is the
//! resource its IRI identifies (OWL 2 distinguishes it from the documents
//! that describe it): a file belongs to an ontology when it declares that
//! `owl:Ontology` or when its terms are `rdfs:isDefinedBy` that IRI. A file
//! homed in Data → Ontologies that declares no ontology of its own and
//! whose terms belong to a declared one is a member file: its page sits
//! beneath the ontology's page instead of being a sidebar entry. A term
//! defined by an ontology no collected file declares, and a member file
//! whose terms belong to several ontologies, are [`MembershipDiagnostic`]s.
use {
    super::{
        ontology_home::{OntologyHome, WrittenPage, source_href},
        rdf_sources::RdfSource,
    },
    crate::publication::{dataset::Dataset, document::file_homes::FileHomes},
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt,
    },
};

const IS_DEFINED_BY: &str = "http://www.w3.org/2000/01/rdf-schema#isDefinedBy";
/// Most distinct defining ontologies one file's terms name.
const MAX_DEFINERS: usize = 64;

/// A file whose ontology links cannot be resolved to one declared ontology.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MembershipDiagnostic {
    /// The file's terms are defined by ontologies no collected file
    /// declares.
    UndeclaredOntology { file: String, ontologies: Vec<NamedNode> },
    /// A member file's terms belong to several declared ontologies; its page
    /// sits beneath the first, and every one lists it.
    AmbiguousMembership { file: String, ontologies: Vec<NamedNode> },
}

impl MembershipDiagnostic {
    /// The stable diagnostic code.
    pub(super) fn code(&self) -> &'static str {
        match self {
            Self::UndeclaredOntology { .. } => "undeclared-ontology",
            Self::AmbiguousMembership { .. } => "ambiguous-ontology-membership",
        }
    }

    /// The file the diagnostic is about.
    pub(super) fn file(&self) -> &str {
        match self {
            Self::UndeclaredOntology { file, .. } |
            Self::AmbiguousMembership { file, .. } => file,
        }
    }
}

impl fmt::Display for MembershipDiagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |ontologies: &[NamedNode]| {
            ontologies
                .iter()
                .map(|ontology| format!("<{}>", ontology.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Self::UndeclaredOntology { ontologies, .. } => {
                write!(
                    formatter,
                    "terms of this file are rdfs:isDefinedBy {}, which no \
                     collected file declares as an owl:Ontology",
                    list(ontologies)
                )
            },
            Self::AmbiguousMembership { ontologies, .. } => {
                write!(
                    formatter,
                    "terms of this file belong to several ontologies, {}; its \
                     page is placed beneath the first",
                    list(ontologies)
                )
            },
        }
    }
}

/// What one file page says about the ontologies it belongs to: a link to
/// each, and its membership diagnostics.
pub(super) struct PageNote {
    pub(super) page:        NamedNode,
    /// The ontologies' titles and links from the page.
    pub(super) part_of:     Vec<(String, String)>,
    pub(super) diagnostics: Vec<MembershipDiagnostic>,
}

impl PageNote {
    /// The note's Markdown topic, or `None` when it has nothing to say.
    pub(super) fn markdown(&self) -> Option<String> {
        if self.part_of.is_empty() && self.diagnostics.is_empty() {
            return None;
        }
        let mut body = String::new();
        if !self.part_of.is_empty() {
            body.push_str("Part of ");
            body.push_str(
                &self
                    .part_of
                    .iter()
                    .map(|(title, link)| format!("[{title}]({link})"))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            body.push_str(".\n\n");
        }
        for diagnostic in &self.diagnostics {
            body.push_str(&format!(
                "> [!WARNING]\n> `{}`: {diagnostic}.\n\n",
                diagnostic.code()
            ));
        }
        Some(body)
    }
}

/// The declaring file of an ontology.
#[derive(Clone, Debug)]
pub(super) struct Declaration {
    pub(super) relative: String,
    pub(super) page:     NamedNode,
}

/// Every ontology of Data → Ontologies with its files.
#[derive(Default)]
pub(super) struct OntologyMembership {
    // bounded: one entry per collected RDF file.
    declared:    BTreeMap<NamedNode, Declaration>,
    /// Each file's declared defining ontologies, other than its own.
    parents:     BTreeMap<String, Vec<NamedNode>>,
    /// Each file's own declared ontology.
    own:         BTreeMap<String, NamedNode>,
    diagnostics: Vec<MembershipDiagnostic>,
}

impl OntologyMembership {
    pub(super) async fn read(
        dataset: &Dataset,
        project: &NamedNode,
        sources: &[RdfSource],
        homes: &FileHomes,
        ontologies: &NamedNode,
    ) -> Result<Self> {
        let mut membership = Self::default();
        // bounded: one entry per collected RDF file.
        let mut definers = BTreeMap::new();
        for source in sources {
            let homed = matches!(
                homes.placement(&source.relative),
                Some(crate::publication::document::file_homes::Placement::Model(
                    subsection
                )) if subsection == ontologies
            );
            if !homed {
                continue;
            }
            if let Some((_, Some(root))) = &source.model {
                ensure!(
                    !membership.declared.contains_key(root),
                    "duplicate-ontology-declaration: <{}> is declared by {} \
                     and {}",
                    root.as_str(),
                    membership.declared[root].relative,
                    source.relative
                );
                membership.declared.insert(root.clone(), Declaration {
                    relative: source.relative.clone(),
                    page:     source.page(project),
                });
                membership.own.insert(source.relative.clone(), root.clone());
            }
            definers.insert(
                source.relative.clone(),
                Self::definers(dataset, source).await?,
            );
        }
        for (file, targets) in definers {
            let own = membership.own.get(&file);
            let (declared, undeclared): (Vec<_>, Vec<_>) = targets
                .into_iter()
                .filter(|target| Some(target) != own)
                .partition(|target| membership.declared.contains_key(target));
            if !undeclared.is_empty() {
                membership.diagnostics.push(
                    MembershipDiagnostic::UndeclaredOntology {
                        file:       file.clone(),
                        ontologies: undeclared,
                    },
                );
            }
            if own.is_none() && declared.len() > 1 {
                membership.diagnostics.push(
                    MembershipDiagnostic::AmbiguousMembership {
                        file:       file.clone(),
                        ontologies: declared.clone(),
                    },
                );
            }
            if !declared.is_empty() {
                membership.parents.insert(file, declared);
            }
        }
        for diagnostic in &membership.diagnostics {
            tracing::warn!(
                code = diagnostic.code(),
                source = diagnostic.file(),
                "{diagnostic}"
            );
        }
        Ok(membership)
    }

    /// The distinct ontologies the file's terms are `rdfs:isDefinedBy`.
    async fn definers(
        dataset: &Dataset,
        source: &RdfSource,
    ) -> Result<BTreeSet<NamedNode>> {
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?ontology WHERE {{ {} FILTER(isIRI(?term) && \
                 isIRI(?ontology)) }} ORDER BY ?ontology LIMIT {}",
                source
                    .view
                    .pattern(&format!("?term <{IS_DEFINED_BY}> ?ontology"), 0),
                MAX_DEFINERS + 1
            ))
            .await?;
        let mut found = BTreeSet::new();
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(ontology) = &row["ontology"] {
                found.insert(ontology.clone());
            }
            ensure!(
                found.len() <= MAX_DEFINERS,
                "{} names more than {MAX_DEFINERS} defining ontologies",
                source.relative
            );
        }
        Ok(found)
    }

    /// The ontology whose page a member file sits beneath: the first
    /// declared ontology its terms belong to, when it declares none itself.
    pub(super) fn parent(&self, relative: &str) -> Option<&Declaration> {
        if self.own.contains_key(relative) {
            return None;
        }
        self.parents
            .get(relative)
            .and_then(|parents| parents.first())
            .map(|ontology| &self.declared[ontology])
    }

    /// The ontologies whose Overview lists `relative`, other than its own.
    pub(super) fn listed_under(&self, relative: &str) -> Vec<&Declaration> {
        self.parents
            .get(relative)
            .into_iter()
            .flatten()
            .map(|ontology| &self.declared[ontology])
            .collect()
    }

    /// Give each ontology its member files and each file page its note.
    pub(super) fn attach(
        &self,
        homes: &mut [OntologyHome],
        written: &[WrittenPage],
    ) -> Vec<PageNote> {
        let mut notes = Vec::new(); // bounded: one per written page.
        for page in written {
            let listed = self.listed_under(&page.relative);
            let mut part_of = Vec::new(); // bounded: MAX_DEFINERS.
            for declaration in &listed {
                if let Some(home) = homes
                    .iter_mut()
                    .find(|home| home.relative == declaration.relative)
                {
                    home.members.push(page.clone());
                    part_of.push((
                        home.title.clone(),
                        source_href(&page.relative, &home.relative),
                    ));
                }
            }
            notes.push(PageNote {
                page: page.page.clone(),
                part_of,
                diagnostics: self
                    .diagnostics(&page.relative)
                    .cloned()
                    .collect(),
            });
        }
        notes
    }

    /// The diagnostics of `relative`.
    pub(super) fn diagnostics(
        &self,
        relative: &str,
    ) -> impl Iterator<Item = &MembershipDiagnostic> {
        self.diagnostics
            .iter()
            .filter(move |diagnostic| diagnostic.file() == relative)
    }
}
