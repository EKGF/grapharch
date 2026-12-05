//! An ontology a zero-configuration build discovers: the RDF file homed in
//! Data → Ontologies that declares one `owl:Ontology`, its page, and whether
//! its specification can be generated.
use {
    super::ontology_summary::OntologySummary,
    crate::publication::{
        stable_route::{OntologySlug, PdfRoute, SPECIFICATIONS},
        view::RevisionView,
    },
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::path::PathBuf,
};

/// The status every generated specification of a discovered ontology shows:
/// GraphArch generated it from the source file; nobody approved it.
pub(super) const PUBLICATION_STATUS: &str = "Generated preview";

/// One discovered ontology and its page.
pub(super) struct OntologyHome {
    /// The source file, absolute.
    pub(super) path:        PathBuf,
    /// The source file, relative to the repository root.
    pub(super) relative:    String,
    /// The file's collector, whose snapshot `view` reads.
    pub(super) view:        RevisionView,
    pub(super) ontology:    NamedNode,
    pub(super) page:        NamedNode,
    pub(super) title:       String,
    /// The ontology's slug, which also names its specification and PDF.
    pub(super) slug:        OntologySlug,
    /// The other files whose terms belong to the ontology, in path order.
    pub(super) members:     Vec<WrittenPage>,
    /// A republished vendored copy's listing and notice; `None` for the
    /// project's own ontology.
    pub(super) republished: Option<Republished>,
}

/// What the site says of a vendored ontology it republishes.
#[derive(Clone)]
pub(super) struct Republished {
    /// Its publisher, version, licence and official specification.
    pub(super) listing: crate::publication::vendored::VendoredListing,
    /// The External notice that opens the copy's page.
    pub(super) notice:  String,
}

impl Republished {
    /// The republication of `provenance`, if it is a vendored copy.
    pub(super) fn of(
        provenance: &crate::publication::vendored::Provenance,
    ) -> Option<Self> {
        let listing = provenance.listing()?;
        let notice = listing.markdown(
            &provenance.note(),
            crate::publication::vendored::VendoredOntologies::Publish,
        );
        Some(Self { listing, notice })
    }
}

/// One file page of Data, as written.
#[derive(Clone)]
pub(super) struct WrittenPage {
    /// The source file, absolute.
    pub(super) path:     PathBuf,
    /// The source file, relative to the repository root.
    pub(super) relative: String,
    /// The file's collector, whose snapshot `view` reads.
    pub(super) view:     RevisionView,
    pub(super) page:     NamedNode,
    pub(super) title:    String,
    /// Whether the file declares an `owl:Ontology` of its own; a
    /// specification, which documents one ontology, cannot take it in.
    pub(super) declares: bool,
}

impl OntologyHome {
    /// The route of the ontology's specification, `spec/<slug>`, without a
    /// trailing `/`.
    pub(super) fn specification_route(&self) -> String {
        format!("{SPECIFICATIONS}{}", self.slug.as_str())
    }

    /// The link to the specification published at `route` from a topic of
    /// the ontology's page, whose Markdown links resolve from the page's
    /// source path.
    pub(super) fn specification_href(&self, route: &str) -> String {
        href(&self.relative, &format!("{route}/"))
    }

    /// The site route of the specification's PDF edition, `pdf/<slug>.pdf`.
    pub(super) fn pdf_route(&self) -> PdfRoute {
        PdfRoute::new(self.slug.as_str(), None)
    }

    /// The link to the PDF edition from the specification's pages.
    pub(super) fn pdf_href(&self) -> String {
        let depth = self.specification_route().matches('/').count() + 1;
        self.pdf_route().href(&"../".repeat(depth))
    }

    /// The slug that names the specification's files.
    pub(super) fn file_slug(&self) -> crate::publication::pdf_name::Slug {
        self.slug.slug().clone()
    }

    /// Decide whether the specification can be generated, from the summary
    /// and the date Git last changed the file.
    pub(super) async fn readiness(
        &self,
        summary: &OntologySummary,
        committed: Option<String>,
    ) -> Result<Readiness> {
        if !http(&summary.iri) {
            return Ok(Readiness::Gap(SpecificationGap::NonHttpIdentity));
        }
        if !self.defines_terms().await? {
            return Ok(Readiness::Gap(SpecificationGap::NoDefinedTerms));
        }
        let Some(date) = summary.declared.clone().or(committed) else {
            return Ok(Readiness::Gap(
                SpecificationGap::NoPublicationDate,
            ));
        };
        Ok(Readiness::Ready(SpecificationMetadata {
            date,
            this_version: summary
                .version_iri
                .clone()
                .filter(http)
                .unwrap_or_else(|| summary.iri.clone()),
            latest_version: summary.iri.clone(),
            license: summary.licenses.iter().find_map(|license| {
                match license {
                    Term::NamedNode(iri) if http(iri) => Some(iri.clone()),
                    _ => None,
                }
            }),
        }))
    }

    /// Whether a class or property of the file is `rdfs:isDefinedBy` the
    /// ontology: the terms a specification documents.
    async fn defines_terms(&self) -> Result<bool> {
        Ok(self.count_defined().await? > 0)
    }

    async fn count_defined(&self) -> Result<u64> {
        let mut rows = self
            .view
            .dataset()
            .select(format!(
                "SELECT (COUNT(DISTINCT ?subject) AS ?n) WHERE {{ VALUES ?kind \
                 {{ <http://www.w3.org/2002/07/owl#Class> \
                 <http://www.w3.org/2002/07/owl#ObjectProperty> \
                 <http://www.w3.org/2002/07/owl#DatatypeProperty> }} {} \
                 FILTER(isIRI(?subject)) }}",
                self.view.pattern(
                    &format!(
                        "?subject a ?kind ; \
                         <http://www.w3.org/2000/01/rdf-schema#isDefinedBy> \
                         {}",
                        self.ontology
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
}

fn http(iri: &NamedNode) -> bool {
    iri.as_str().starts_with("https://") || iri.as_str().starts_with("http://")
}

/// Whether a discovered ontology's specification is generated.
pub(super) enum Readiness {
    Ready(SpecificationMetadata),
    /// A configured target publishes the specification at this route.
    Configured(String),
    Gap(SpecificationGap),
}

/// The publication metadata a specification takes from its ontology.
pub(super) struct SpecificationMetadata {
    /// `YYYY-MM-DD`: the ontology's `dct:modified` or `dct:issued`, or else
    /// the date Git last changed the file.
    pub(super) date:           String,
    /// The `owl:versionIRI` when it is an HTTP(S) IRI, else the ontology IRI.
    pub(super) this_version:   NamedNode,
    pub(super) latest_version: NamedNode,
    pub(super) license:        Option<NamedNode>,
}

/// Why a discovered ontology has no generated specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpecificationGap {
    /// The ontology IRI is not an HTTP(S) IRI, so it has no version links.
    NonHttpIdentity,
    /// No class or property is `rdfs:isDefinedBy` the ontology.
    NoDefinedTerms,
    /// Neither the ontology nor Git dates the file.
    NoPublicationDate,
}

impl SpecificationGap {
    /// The stable diagnostic code.
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::NonHttpIdentity => "ontology-specification-non-http-identity",
            Self::NoDefinedTerms => "ontology-specification-no-defined-terms",
            Self::NoPublicationDate => "ontology-specification-no-date",
        }
    }

    /// The reason, as the ontology's page states it.
    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::NonHttpIdentity => {
                "the ontology IRI is not an HTTP(S) IRI to cite as its version"
            },
            Self::NoDefinedTerms => {
                "no class or property of the file is rdfs:isDefinedBy the \
                 ontology"
            },
            Self::NoPublicationDate => {
                "the ontology declares no dct:modified or dct:issued date and \
                 Git records none for the file"
            },
        }
    }
}

/// The link from a topic of the page of the file at `from` to the page of
/// the file at `to`; Markdown links resolve by source path.
pub(super) fn source_href(from: &str, to: &str) -> String {
    format!("{}{to}", "../".repeat(from.matches('/').count()))
}

/// The link from a topic of the page of the file at `relative`, whose
/// Markdown links resolve from that source path, to the page at `route`.
pub(super) fn href(relative: &str, route: &str) -> String {
    format!(
        "{}{route}index.html",
        "../".repeat(relative.matches('/').count())
    )
}
