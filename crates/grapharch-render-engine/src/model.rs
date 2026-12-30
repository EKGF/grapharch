use {
    super::term_anchors::{TermAnchors, TermPlace},
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::{Dataset, Rows, identity},
        namespace::term,
        reference::{LinkMedium, TermLink},
        resolved_plan::ResolvedPlan,
        validated_revision::ValidatedRevision,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    serde::{Deserialize, Serialize},
    std::collections::HashMap,
};

pub struct Plan {
    pub dataset:          Dataset,
    pub handle:           ResolvedPlan,
    pub source:           RevisionView,
    pub project:          NamedNode,
    pub target:           NamedNode,
    pub revision:         NamedNode,
    pub scope:            NamedNode,
    pub profile:          NamedNode,
    pub renderer:         grapharch_core::definitions::Renderer,
    pub destination:      String,
    pub title:            String,
    link_index:           HashMap<NamedNode, String>,
    term_anchors:         TermAnchors,
    pub abbreviations:    std::sync::Arc<super::abbreviations::Abbreviations>,
    pub conformance:      super::normative::Conformance,
    /// What quality issues found while rendering do to the publication.
    pub policy:           grapharch_core::build_policy::BuildPolicy,
    /// What the publication may hold.
    pub capacity: grapharch_core::publication_capacity::PublicationCapacity,
    /// The severities the project declares per issue code.
    pub issue_severities: grapharch_core::issue_severity::SeverityOverrides,
    pub images:           super::collected_images::Images,
    pub quality_evidence: super::quality::EvidenceIndex,
    pub quality:          Vec<grapharch_core::diagnostics::Diagnostic>,
    pub provenance:       super::provenance::Provenance,
    /// Entry files of the project's targets, for links by target IRI.
    pub targets:          grapharch_core::target_links::TargetLinks,
    /// Named PDF edition of a PDF-producing renderer.
    pub pdf_file:         Option<String>,
    /// Where a website publishes a copy of `pdf_file` whose name has no
    /// version.
    pub pdf_copy:         Option<String>,
    /// Where pages link the PDF edition when the website that embeds them
    /// moves it elsewhere; else they link `pdf_file`.
    pub pdf_link:         Option<String>,
    /// Whether a website compiles its companion PDF (`ga:pairedPdf`).
    pub companion_pdf:    bool,
    /// The website bar atop an embedded specification edition.
    pub site_bar:         Option<super::site_bar::SiteBar>,
    pub term_targets:
        Option<std::sync::Arc<grapharch_core::reference::NamespaceTargets>>,
}

/// Per-book result carried with its parent's atomic publication manifest.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookPublication {
    /// Resolved BookPlan identity.
    pub plan:       String,
    /// Module or ontology identity.
    pub subject:    String,
    /// Relative HTML entry point.
    pub html:       String,
    /// Relative PDF route when generation succeeded.
    pub pdf:        Option<String>,
    /// Execution state, ready or failed.
    pub status:     String,
    /// Whether a verified previously generated PDF was reused.
    pub reused:     bool,
    /// Fingerprint of the effective compiler input.
    pub digest:     String,
    /// SHA-256 of published PDF bytes.
    pub pdf_digest: Option<String>,
}

/// Provenance and fixed artifact ownership for one completed publication.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationManifest {
    /// Manifest format version.
    pub version:        u32,
    /// Project identity.
    pub project:        String,
    /// Target identity.
    pub target:         String,
    /// Validated source revision.
    pub input_revision: String,
    /// Immutable publication plan.
    pub plan:           String,
    /// Pinned view of the completed plan.
    pub plan_snapshot:  String,
    /// Scope definition of an arranging renderer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope:          Option<String>,
    /// Publication profile of an arranging renderer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile:        Option<String>,
    /// Output engine.
    pub renderer:       String,
    /// Successful job identity.
    pub job:            String,
    /// Files owned by this generation; bounded by the renderer's
    /// artifact budgets.
    pub files:          Vec<String>,
    /// Results of independently rendered books, pinned to this publication.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub books:          Vec<BookPublication>,
    /// What quality issues did to this publication.
    #[serde(default)]
    pub policy:         grapharch_core::build_policy::BuildPolicy,
    /// Every quality issue of this publication.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics:    Vec<grapharch_core::diagnostics::Diagnostic>,
    /// The named PDF edition among `files`, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf:            Option<String>,
    /// Media types and negotiation of an RDF target's `files`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rdf:            Option<super::rdf_publication::RdfPublication>,
}

impl PublicationManifest {
    /// Maximum serialized publication metadata read or written per manifest.
    pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
}

impl Plan {
    /// Decide what one issue found while rendering does, with the severity
    /// the project declares for its code.
    pub fn admit(
        &self,
        issue: grapharch_core::diagnostics::Diagnostic,
    ) -> Result<grapharch_core::diagnostics::Diagnostic> {
        self.policy.admit(self.issue_severities.apply(issue))
    }
}

impl Plan {
    pub async fn read(dataset: Dataset, handle: ResolvedPlan) -> Result<Self> {
        let view = RevisionView::new(dataset.clone(), handle.snapshot.clone());
        ensure!(
            view.has_type(&handle.id, "Plan").await?,
            "missing publication plan {}",
            handle.id
        );
        let project = view.node(&handle.id, "project").await?;
        let target = view.node(&handle.id, "target").await?;
        let revision = view.node(&handle.id, "inputRevision").await?;
        ValidatedRevision::new(dataset.clone())
            .require(project.as_str(), &revision)
            .await?;
        ensure!(
            handle.id ==
                identity("publication-plan", &[
                    project.as_str(),
                    target.as_str(),
                    revision.as_str()
                ]),
            "publication plan identity disagrees with its provenance"
        );
        let source = RevisionView::new(dataset.clone(), revision.clone());
        let scope = view.node(&handle.id, "scope").await?;
        let profile = view.node(&handle.id, "profile").await?;
        let renderer = view.renderer(&handle.id).await?;
        let destination = view.text(&handle.id, "destination").await?;
        ensure!(
            source.node(&target, "scope").await? == scope &&
                source.node(&target, "profile").await? == profile &&
                source.renderer(&target).await? == renderer &&
                source.text(&target, "destination").await? == destination,
            "plan does not match its pinned target definition"
        );
        let title = match declared_title(&source, &target).await? {
            Some(title) => title,
            None if renderer ==
                grapharch_core::definitions::Renderer::Website =>
            {
                title(&source, &project).await?
            },
            None => target.as_str().to_owned(),
        };
        let conformance =
            super::normative::Conformance::read(&source, &target).await?;
        let (quality, quality_evidence) =
            super::quality::read(&view, &handle.id, &dataset).await?;
        let issue_severities =
            grapharch_core::issue_severity::SeverityOverrides::read(
                &source, &project, &profile,
            )
            .await?;
        // Issues carry the severity the project declares for their code.
        let quality = quality
            .into_iter()
            .map(|issue| issue_severities.apply(issue))
            .collect();
        let mut plan = Self {
            dataset,
            handle,
            source,
            project,
            target,
            revision,
            scope,
            profile,
            renderer,
            destination,
            title,
            link_index: HashMap::new(),
            term_anchors: TermAnchors::default(),
            images: Default::default(),
            abbreviations: Default::default(),
            conformance,
            policy: Default::default(),
            capacity: Default::default(),
            issue_severities,
            quality,
            quality_evidence,
            provenance: Default::default(),
            targets: Default::default(),
            pdf_file: None,
            pdf_copy: None,
            pdf_link: None,
            companion_pdf: true,
            site_bar: None,
            term_targets: None,
        };
        plan.abbreviations = std::sync::Arc::new(
            super::abbreviations::Abbreviations::read(&plan).await?,
        );
        plan.provenance = super::provenance::Provenance::read(&plan).await?;
        plan.targets = grapharch_core::target_links::TargetLinks::read(
            &plan.dataset,
            &plan.source,
            &plan.project,
            &plan.target,
            None,
        )
        .await?;
        if plan.renderer != grapharch_core::definitions::Renderer::Website {
            plan.index_links().await?;
        }
        Ok(plan)
    }

    pub async fn show_pdf_provenance(&self) -> Result<bool> {
        match self
            .source
            .optional(&self.profile, "showProvenance")
            .await?
        {
            None => Ok(true),
            Some(Term::Literal(value))
                if value == oxrdf::Literal::from(true) =>
            {
                Ok(true)
            },
            Some(Term::Literal(value))
                if value == oxrdf::Literal::from(false) =>
            {
                Ok(false)
            },
            _ => anyhow::bail!("profile showProvenance must be true or false"),
        }
    }

    /// A boolean profile switch for generated material, on unless declared
    /// false.
    pub async fn profile_flag(&self, field: &str) -> Result<bool> {
        match self.source.optional(&self.profile, field).await? {
            None => Ok(true),
            Some(Term::Literal(value))
                if value == oxrdf::Literal::from(true) =>
            {
                Ok(true)
            },
            Some(Term::Literal(value))
                if value == oxrdf::Literal::from(false) =>
            {
                Ok(false)
            },
            _ => anyhow::bail!("profile {field} must be true or false"),
        }
    }

    pub async fn toc_depth(&self) -> Result<Option<usize>> {
        let value = match self.source.optional(&self.target, "tocDepth").await?
        {
            Some(value) => Some(value),
            None => self.source.optional(&self.profile, "tocDepth").await?,
        };
        let Some(value) = value else { return Ok(None) };
        let Term::Literal(value) = value else {
            anyhow::bail!("tocDepth must be an integer")
        };
        ensure!(
            value.datatype().as_str() ==
                "http://www.w3.org/2001/XMLSchema#integer",
            "tocDepth must have datatype xsd:integer"
        );
        let depth = value.value().parse::<usize>()?;
        ensure!(
            (1..=8).contains(&depth),
            "tocDepth must be between one and eight"
        );
        Ok(Some(depth))
    }

    pub fn is_html(&self) -> bool {
        matches!(
            self.renderer.as_str(),
            "html" | "specification" | "specification-pages" | "bookshelf"
        )
    }

    pub async fn entries(&self) -> Result<Rows> {
        self.ordered_entries(false).await
    }

    pub async fn ordered_entries(&self, companion_pdf: bool) -> Result<Rows> {
        let entries = Dataset::logical_pattern(
            &self.handle.snapshot,
            &format!("{} {} ?entry", self.handle.id, term("entry")),
            0,
        );
        let fields = Dataset::logical_pattern(
            &self.handle.snapshot,
            &format!(
                "?entry {} ?fragment ; {} ?component ; {} ?placement ; {} \
                 ?order ; {} ?fragmentOrder",
                term("fragment"),
                term("component"),
                term("placement"),
                term("order"),
                term("fragmentOrder")
            ),
            1,
        );
        let (rank, classification) = if companion_pdf {
            (
                "?sectionRank",
                format!(
                    "{} {}",
                    self.companion_pages(),
                    self.companion_order()
                ),
            )
        } else {
            ("", String::new())
        };
        self.dataset
            .select(format!(
                "SELECT ?entry ?fragment ?component ?placement ?order \
                 ?fragmentOrder {rank} WHERE {{ {entries} {fields} \
                 {classification} }}
                 ORDER BY {rank} ?order ?fragmentOrder ?entry"
            ))
            .await
    }

    /// Leaves out the pages that only the website shows.
    fn companion_pages(&self) -> String {
        let owner = self
            .source
            .pattern(&format!("?fragment {} ?page", term("partOf")), 6);
        let website_only = self
            .source
            .pattern(&format!("?page {} true", term("websiteOnly")), 7);
        format!(
            "FILTER NOT EXISTS {{ {owner} FILTER EXISTS {{ {website_only} }} \
             }}"
        )
    }

    fn companion_order(&self) -> String {
        use grapharch_core::{
            ADR_INDEX_CLASS as INDEX_CLASS,
            ADR_RECORD_CLASS as RECORD_CLASS,
        };
        let owner = self
            .source
            .pattern(&format!("?fragment {} ?page", term("partOf")), 3);
        let index = self
            .source
            .pattern(&format!("?page a {}", term(INDEX_CLASS)), 4);
        let record = self
            .source
            .pattern(&format!("?page a {}", term(RECORD_CLASS)), 5);
        // Preserve existing appendices and then append the ADR index and
        // records.
        format!(
            "BIND(IF(EXISTS {{ {owner} FILTER EXISTS {{ {index} }} }}, 2,
                 IF(EXISTS {{ {owner} FILTER EXISTS {{ {record} }} }}, 3, 0)) \
             AS ?sectionRank)"
        )
    }

    pub async fn assets(&self) -> Result<Rows> {
        let pattern = Dataset::logical_pattern(
            &self.handle.snapshot,
            &format!("{} {} ?asset", self.handle.id, term("asset")),
            0,
        );
        self.dataset
            .select(format!(
                "SELECT DISTINCT ?asset WHERE {{ {pattern} }} ORDER BY ?asset"
            ))
            .await
    }

    pub fn manifest(&self, job: &str) -> PublicationManifest {
        // Fixed document outputs; bounded retained image routes are appended
        // after their bytes are restored and verified.
        let files = if self.renderer ==
            grapharch_core::definitions::Renderer::Specification
        {
            ["index.html", "style.css", "main.typ"]
                .into_iter()
                .map(String::from)
                .chain(self.pdf_file.iter().cloned())
                .collect()
        } else if self.is_html() {
            vec!["index.html".into(), "style.css".into()]
        } else {
            // Website, paginated and bookshelf renderers report their own
            // files; a Typst target owns only its named PDF.
            self.pdf_file.iter().cloned().collect()
        };
        PublicationManifest {
            version: 1,
            project: self.project.as_str().to_owned(),
            target: self.target.as_str().to_owned(),
            input_revision: self.revision.as_str().to_owned(),
            plan: self.handle.id.as_str().to_owned(),
            plan_snapshot: self.handle.snapshot.as_str().to_owned(),
            scope: Some(self.scope.as_str().to_owned()),
            profile: Some(self.profile.as_str().to_owned()),
            renderer: self.renderer.as_str().to_owned(),
            job: job.into(),
            files,
            books: Vec::new(),
            diagnostics: Vec::new(),
            policy: Default::default(),
            pdf: self.pdf_file.clone(),
            rdf: None,
        }
    }
}

/// The title of `subject` as a resource, or else its IRI.
pub async fn title(view: &RevisionView, subject: &NamedNode) -> Result<String> {
    Ok(declared_title(view, subject)
        .await?
        .unwrap_or_else(|| subject.as_str().to_owned()))
}

/// The title that `page` shows, which its own file decides, or else its IRI.
pub async fn page_title(
    view: &RevisionView,
    page: &NamedNode,
) -> Result<String> {
    let predicate = NamedNode::new("http://purl.org/dc/terms/title")?;
    Ok(
        view.page_text(page, &predicate).await?.map_or_else(
            || page.as_str().to_owned(),
            |title| title.value().to_owned(),
        ),
    )
}

pub(super) async fn declared_title(
    view: &RevisionView,
    subject: &NamedNode,
) -> Result<Option<String>> {
    let predicate = NamedNode::new("http://purl.org/dc/terms/title")?;
    match view.optional_by(subject, &predicate).await? {
        Some(Term::Literal(title)) => Ok(Some(title.value().to_owned())),
        None => Ok(None),
        _ => anyhow::bail!("{subject} title must be a literal"),
    }
}

pub fn node(term: &Term) -> Result<&NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node),
        _ => anyhow::bail!("plan entry reference must be an IRI"),
    }
}

impl Plan {
    pub fn anchor(
        &self,
        placement: &NamedNode,
        fragment: Option<&NamedNode>,
    ) -> String {
        identity("anchor", &[
            self.target.as_str(),
            placement.as_str(),
            fragment.map(NamedNode::as_str).unwrap_or("section"),
        ])
        .as_str()
        .replace(':', "-")
    }

    /// The readable anchor of the term whose fragment has the anchor
    /// `fragment`, when it has one. The heading of the term carries it.
    pub fn term_anchor(&self, fragment: &str) -> Option<&str> {
        self.term_anchors.get(fragment)
    }

    async fn index_links(&mut self) -> Result<()> {
        let entries = Dataset::logical_pattern(
            &self.handle.snapshot,
            &format!("{} {} ?entry", self.handle.id, term("entry")),
            0,
        );
        let fields = Dataset::logical_pattern(
            &self.handle.snapshot,
            &format!(
                "?entry {} ?fragment ; {} ?placement ; {} ?order ; {} \
                 ?fragmentOrder",
                term("fragment"),
                term("placement"),
                term("order"),
                term("fragmentOrder")
            ),
            1,
        );
        // An omitted subject links to the fragment that counts it.
        let subjects = self.source.pattern(
            &format!(
                "?fragment {}|{} ?subject",
                term("subject"),
                term("omittedSubject")
            ),
            2,
        );
        let names = self.source.pattern(
            &format!("?fragment {} ?name", term("termAnchor")),
            3,
        );
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?subject ?fragment ?placement ?order \
                 ?fragmentOrder ?entry ?name WHERE {{ {entries} {fields} \
                 {subjects} OPTIONAL {{ {names} }} }} ORDER BY ?order \
                 ?fragmentOrder ?entry ?subject"
            ))
            .await?;
        let mut count = 0;
        let mut found = Vec::new(); // bounded: LINK_INDEX_ENTRIES.
        let mut places: Vec<TermPlace> = Vec::new(); // bounded: as above.
        while let Some(row) = rows.next().await? {
            count += 1;
            ensure!(
                count <= grapharch_core::family_limits::LINK_INDEX_ENTRIES,
                "publication link index exceeds {}-entry budget",
                grapharch_core::family_limits::LINK_INDEX_ENTRIES
            );
            let subject = node(&row["subject"])?;
            let anchor = self.anchor(
                node(&row["placement"])?,
                Some(node(&row["fragment"])?),
            );
            if let Some(Term::Literal(name)) = row.get("name") &&
                places.last().is_none_or(|last| last.fragment != anchor)
            {
                places.push(TermPlace {
                    fragment: anchor.clone(),
                    subject:  subject.clone(),
                    name:     name.value().to_owned(),
                });
            }
            found.push((subject.clone(), anchor));
        }
        let names = places.iter().map(|place| place.name.as_str()).collect();
        let taken = TermAnchors::taken(self, &names).await?;
        self.term_anchors = TermAnchors::of(places, &taken);
        for (subject, anchor) in found {
            let anchor = self.term_anchor(&anchor).unwrap_or(&anchor);
            let link = format!("#{anchor}");
            self.link_index.entry(subject).or_insert(link);
        }
        self.index_row_links().await
    }

    /// Subjects documented by rows of a placed fragment link to their row.
    async fn index_row_links(&mut self) -> Result<()> {
        let entries = Dataset::logical_pattern(
            &self.handle.snapshot,
            &format!(
                "{} {} ?entry . ?entry {} ?fragment ; {} ?placement ; {} \
                 ?order ; {} ?fragmentOrder",
                self.handle.id,
                term("entry"),
                term("fragment"),
                term("placement"),
                term("order"),
                term("fragmentOrder")
            ),
            0,
        );
        let rows_of = self.source.pattern(
            &format!("?fragment {} ?subject", term("rowSubject")),
            1,
        );
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?subject ?fragment ?placement ?order \
                 ?fragmentOrder WHERE {{ {entries} {rows_of} }} ORDER BY \
                 ?order ?fragmentOrder ?fragment ?subject"
            ))
            .await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            count += 1;
            ensure!(
                count <= grapharch_core::family_limits::LINK_INDEX_ENTRIES,
                "publication row link index exceeds {}-entry budget",
                grapharch_core::family_limits::LINK_INDEX_ENTRIES
            );
            let subject = &node(&row["subject"])?;
            let prefix = self.anchor(
                node(&row["placement"])?,
                Some(node(&row["fragment"])?),
            );
            let label = grapharch_core::anchor::SubjectAnchor::new(subject);
            self.link_index
                .entry((*subject).clone())
                .or_insert(format!("#{prefix}-h-{}", label.label()));
        }
        Ok(())
    }

    /// Where a name in a class diagram leads in `medium`; `None` when no page
    /// about it is known. A document that has no map of term pages leads
    /// to the IRI.
    pub fn diagram_link(
        &self,
        destination: &str,
        medium: LinkMedium,
    ) -> Result<Option<String>> {
        let iri = NamedNode::new(destination)?;
        if let Some(anchor) = self.link_index.get(&iri) {
            return Ok(Some(anchor.clone()));
        }
        grapharch_renderers_class_diagram::validate_external(destination)?;
        let Some(targets) = &self.term_targets else {
            return Ok(Some(destination.into()));
        };
        let url = url::Url::parse(destination)?;
        Ok(match targets.link(&url, medium) {
            Some(TermLink::To(href)) => Some(href),
            Some(TermLink::Unreachable) | None => None,
        })
    }

    pub fn content_anchor(&self, subject: &NamedNode) -> Option<&str> {
        self.link_index.get(subject).map(String::as_str)
    }

    pub async fn link(
        &self,
        destination: &str,
        local_prefix: &str,
    ) -> Result<String> {
        if let Some(local) = destination.strip_prefix('#') {
            return Ok(if local.is_empty() {
                format!("#{local_prefix}")
            } else {
                format!("#{local_prefix}-h-{local}")
            });
        }
        let iri = NamedNode::new(destination).map_err(|_| {
            anyhow::anyhow!(
                "relative links require a collected asset or a subject IRI: \
                 {destination}"
            )
        })?;
        // Specification, page and PDF content renders at the destination root.
        if let Some(href) = self.targets.resolve(iri.as_str(), "index.html")? {
            return Ok(href);
        }
        if let Some(anchor) = self.link_index.get(&iri) {
            return Ok(anchor.clone());
        }
        let destination = if self
            .source
            .has_type(&iri, "ExternalReference")
            .await?
        {
            match self.source.optional(&iri, "url").await? {
                Some(Term::Literal(url)) => url.value().to_owned(),
                None => destination.to_owned(),
                _ => anyhow::bail!("external reference URL must be a literal"),
            }
        } else {
            destination.to_owned()
        };
        let url = url::Url::parse(&destination)?;
        ensure!(
            matches!(url.scheme(), "http" | "https" | "mailto"),
            "unresolved or unsupported link: {destination}"
        );
        Ok(destination)
    }
}

impl Plan {
    pub async fn section_kind(&self, placement: &NamedNode) -> Result<String> {
        let kind = match self.source.optional(placement, "sectionKind").await? {
            None => "section".to_owned(),
            Some(Term::Literal(kind)) => kind.value().to_owned(),
            _ => anyhow::bail!("sectionKind must be a literal"),
        };
        ensure!(
            matches!(
                kind.as_str(),
                "section" |
                    "appendix" |
                    "glossary" |
                    "references" |
                    "abstract" |
                    "status" |
                    "preface"
            ),
            "unsupported section kind {kind}"
        );
        Ok(kind)
    }
}
