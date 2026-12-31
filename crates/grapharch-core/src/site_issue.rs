//! Source problems a website's Data section and site chrome resolve with a
//! fallback. Each is a typed quality issue under the build policy: the site
//! is still produced, the quality-issues report lists the issue, and
//! `--strict` or `--fail-fast` decide what it does to the run.
use {
    super::{
        dataset::{Stage, identity},
        diagnostics::{Diagnostic, Severity},
        quality_result::QualityResult,
        subject_limit::SubjectLimit,
        thing_limit::ThingLimit,
        writer::GraphWriter,
    },
    anyhow::Result,
    oxrdf::{GraphName, NamedNode, Quad},
    std::fmt,
};

/// The part of a build that records site issues. Each replaces only what it
/// recorded itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueRecorder {
    /// The pages of RDF files.
    RdfPages,
    /// The subjects that the pages of RDF files leave out.
    RdfPageLimits,
    /// The definitions of the website that a generated one stands for.
    Definitions,
    /// The hints that refine the website.
    Hints,
    /// The configured website and its chapters.
    Website,
    /// The published specifications.
    Specifications,
    /// The pages a website has no room for.
    WebsitePages,
    /// The menus of a website.
    Navigation,
    /// The grouped ontology PDFs.
    GroupedPdfs,
    /// The public address of an inferred website.
    SiteAddress,
}

impl IssueRecorder {
    fn processor(self) -> &'static str {
        match self {
            Self::RdfPages => "urn:grapharch:site-issues:rdf-pages",
            Self::RdfPageLimits => "urn:grapharch:site-issues:rdf-page-limits",
            Self::Definitions => "urn:grapharch:site-issues:definitions",
            Self::Hints => "urn:grapharch:site-issues:hints",
            Self::Website => "urn:grapharch:site-issues:website",
            Self::Specifications => "urn:grapharch:site-issues:specifications",
            Self::Navigation => "urn:grapharch:site-issues:navigation",
            Self::WebsitePages => "urn:grapharch:site-issues:website-pages",
            Self::GroupedPdfs => "urn:grapharch:site-issues:grouped-pdfs",
            Self::SiteAddress => "urn:grapharch:site-issues:site-address",
        }
    }
}

/// One source problem and the fallback that was applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteIssue {
    /// Two files would share one Data route or declared slug; the later
    /// one is published at a numbered or hashed alternative.
    CollidingDataRoute {
        route:    String,
        first:    String,
        second:   String,
        fallback: String,
    },
    /// Two files declare the same `owl:Ontology`; the first declares it.
    DuplicateOntologyDeclaration {
        ontology: NamedNode,
        first:    String,
        second:   String,
    },
    /// Two specification targets document one file; the first is kept.
    DuplicateSpecificationTarget {
        source:  String,
        kept:    String,
        dropped: String,
    },
    /// Two published specifications share a slug, and so a route; the
    /// first in display order keeps it and the other is skipped.
    DuplicateSpecificationRoute {
        slug:    String,
        kept:    NamedNode,
        dropped: NamedNode,
    },
    /// A `ga:omitChapter` value names no omittable chapter; ignored.
    InvalidOmittedChapter { value: String },
    /// A website target states its address with a property of
    /// specifications, which is not read for a website.
    MisplacedWebsiteAddress {
        target:   NamedNode,
        property: &'static str,
        value:    String,
    },
    /// What a file states about the website is not used, for `reason`.
    UnusableHint {
        file:     String,
        property: String,
        reason:   String,
    },
    /// The hints of a file cannot be read, so none of them is used.
    UnreadableHints { file: String, reason: String },
    /// Several projects could be the one that the website documents, and
    /// nothing says which.
    CompetingProjects { files: Vec<String> },
    /// A website's own chapter or section declaration has a problem that
    /// a fallback resolves; `problem` says which and what is used instead.
    InvalidChapterDeclaration { declaration: NamedNode, problem: String },
    /// A website's own chapter has no section with pages; it has no tab.
    EmptyChapter { declaration: NamedNode },
    /// Neither project nor target has a `dct:title`.
    MissingSiteTitle { fallback: String },
    /// The umbrella that an organization states for its websites cannot be
    /// shown; its name is there instead.
    UnusableOrganizationUmbrella {
        organization: String,
        /// The root repository that states it, when one is named.
        root:         Option<NamedNode>,
        reason:       String,
    },
    /// A file's terms name more defining ontologies than are read.
    TooManyDefiningOntologies { file: String, kept: usize },
    /// A file's terms are defined by ontologies no collected file
    /// declares.
    UndeclaredOntology { file: String, ontologies: Vec<NamedNode> },
    /// A member file's terms belong to several declared ontologies.
    AmbiguousOntologyMembership {
        file:       String,
        ontologies: Vec<NamedNode>,
    },
    /// A file's page documents only the subjects that fit.
    OmittedSubjects {
        file:    String,
        limit:   SubjectLimit,
        shown:   usize,
        omitted: usize,
        /// The file's subjects with a page of their own.
        listed:  usize,
    },
    /// The list on a file's page has no room for all of its terms, which are
    /// on the pages beneath it.
    UnlistedTerms { file: String, listed: usize, unlisted: usize },
    /// Links do not lead to some subjects of the RDF files: `linked` is as
    /// many as a website's link index holds.
    UnlinkedSubjects { linked: usize, unlinked: usize },
    /// The pages of things reached a limit of the website.
    LimitedThings(ThingLimit),
    /// Things of one class have no label, such as `example`.
    UnlabelledThings {
        class:   NamedNode,
        things:  usize,
        example: NamedNode,
    },
    /// A website has no room for some pages, `first` and those after it.
    OmittedPages {
        published: usize,
        omitted:   usize,
        first:     String,
    },
    /// A menu names the page of the file `page`, which could not be read.
    OmittedMenuPage { page: String },
    /// Two files have one website address, and `kept` is published.
    ClaimedPageAddress {
        dropped:   String,
        kept:      String,
        /// The address of the page that is published.
        route:     String,
        /// Whether the addresses are equal, and not only when upper and
        /// lower case are the same.
        same_case: bool,
    },
    /// A page that GraphArch makes is published at another address, because
    /// the authored page `kept` has its own.
    MovedPage {
        title: String,
        route: String,
        moved: String,
        kept:  String,
    },
    /// The page at `path` is not published, because the website writes `file`
    /// at its address.
    ReservedPageAddress { path: String, file: String },
    /// The tabs of the page at `path` have no addresses of their own, because
    /// the page `kept`, or a file of the website, has the address `route`.
    ClaimedTabAddress {
        path:  String,
        route: String,
        kept:  Option<String>,
    },
    /// The page at `path` names `parent` as its parent, which does not lead
    /// to exactly one page with that title.
    StatedParent {
        path:    String,
        parent:  String,
        problem: ParentProblem,
    },
    /// A former address of the page at `path` belongs to another page.
    ClaimedPageAlias { alias: String, path: String },
    /// A grouped PDF was not rendered; its ontologies have their own.
    GroupedPdfFailed { group: String, reason: String },
    /// The public address of the website is not known.
    UnknownSiteAddress { reason: String },
    /// The overlay in `file` states an edition that no file name can have.
    InvalidEdition { file: String, value: String },
}

/// Why the title that a page states does not lead to its parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParentProblem {
    /// No other page has the title.
    Missing,
    /// One page has it apart from upper and lower case, with this title.
    OtherCase(String),
    /// These files have it.
    // bounded: the pages of the website.
    Several(Vec<String>),
    /// The page that has it is beneath the page itself.
    Beneath,
}

impl ParentProblem {
    /// Most files to name in a message.
    const NAMED: usize = 5;
}

impl std::fmt::Display for ParentProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => formatter.write_str("no page has that title"),
            Self::OtherCase(title) => {
                write!(formatter, "the title of the page is {title:?}")
            },
            Self::Several(files) => {
                let named = files.len().min(Self::NAMED);
                write!(
                    formatter,
                    "several pages have that title: {}",
                    files[..named].join(", ")
                )?;
                match files.len() - named {
                    0 => Ok(()),
                    more => write!(formatter, " and {more} more"),
                }
            },
            Self::Beneath => {
                formatter.write_str("that page is beneath the page itself")
            },
        }
    }
}

impl SiteIssue {
    /// The `ga:excludeSourcePath` of `file` whose `path` does not exist.
    pub fn absent_exclusion(file: &str, path: &str) -> Self {
        Self::UnusableHint {
            file:     file.to_owned(),
            property: "ga:excludeSourcePath".to_owned(),
            reason:   format!(
                "there is no file or folder {path:?}, and no .gitignore file \
                 names it"
            ),
        }
    }

    /// The `ga:definitions` of `file` for a website of another tool, where
    /// the file `path` changes nothing.
    pub fn unused_definitions(file: &str, path: &str) -> Self {
        Self::UnusableHint {
            file:     file.to_owned(),
            property: "ga:definitions".to_owned(),
            reason:   format!(
                "{path:?} states nothing about this website, and a website of \
                 another tool has no specifications to build from it"
            ),
        }
    }

    /// The stable diagnostic code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::CollidingDataRoute { .. } => "colliding-data-route",
            Self::DuplicateOntologyDeclaration { .. } => {
                "duplicate-ontology-declaration"
            },
            Self::DuplicateSpecificationTarget { .. } => {
                "duplicate-specification-target"
            },
            Self::DuplicateSpecificationRoute { .. } => {
                "duplicate-specification-route"
            },
            Self::InvalidOmittedChapter { .. } => "invalid-omitted-chapter",
            Self::InvalidChapterDeclaration { .. } => {
                "invalid-chapter-declaration"
            },
            Self::EmptyChapter { .. } => "empty-chapter",
            Self::MisplacedWebsiteAddress { .. } => "misplaced-website-address",
            Self::MissingSiteTitle { .. } => "missing-site-title",
            Self::UnusableOrganizationUmbrella { .. } => {
                "organization-umbrella-unusable"
            },
            Self::UnusableHint { .. } => "unusable-grapharch-hint",
            Self::UnreadableHints { .. } => "unreadable-grapharch-hints",
            Self::CompetingProjects { .. } => "competing-grapharch-projects",
            Self::TooManyDefiningOntologies { .. } => {
                "too-many-defining-ontologies"
            },
            Self::UndeclaredOntology { .. } => "undeclared-ontology",
            Self::AmbiguousOntologyMembership { .. } => {
                "ambiguous-ontology-membership"
            },
            Self::OmittedSubjects { limit, .. } => limit.code(),
            Self::UnlistedTerms { .. } => "rdf-terms-not-listed",
            Self::UnlinkedSubjects { .. } => "rdf-subjects-not-linked",
            Self::LimitedThings(limit) => limit.code(),
            Self::UnlabelledThings { .. } => "missing-source-label",
            Self::OmittedPages { .. } => "website-too-many-pages",
            Self::OmittedMenuPage { .. } => "menu-page-left-out",
            Self::ClaimedPageAddress { .. } |
            Self::ReservedPageAddress { .. } |
            Self::ClaimedTabAddress { .. } |
            Self::MovedPage { .. } => "page-address-claimed",
            Self::StatedParent { .. } => "page-parent-unmatched",
            Self::ClaimedPageAlias { .. } => "route-alias-invalid",
            Self::GroupedPdfFailed { .. } => "pdf-group-failed",
            Self::UnknownSiteAddress { .. } => "site-address-unknown",
            Self::InvalidEdition { .. } => "invalid-edition",
        }
    }

    /// An issue that drops content is an error; one rendered with a
    /// fallback is a warning. A website without an address is complete: it
    /// may be meant for this computer only.
    fn severity(&self) -> Severity {
        match self {
            Self::DuplicateOntologyDeclaration { .. } |
            Self::DuplicateSpecificationTarget { .. } |
            Self::DuplicateSpecificationRoute { .. } |
            Self::EmptyChapter { .. } |
            Self::MisplacedWebsiteAddress { .. } |
            Self::UnreadableHints { .. } |
            Self::CompetingProjects { .. } |
            Self::OmittedSubjects { .. } |
            Self::LimitedThings(
                ThingLimit::Pages { .. } |
                ThingLimit::Crowded { .. } |
                ThingLimit::Text { .. },
            ) |
            Self::OmittedPages { .. } |
            Self::ClaimedPageAddress { .. } |
            Self::ReservedPageAddress { .. } |
            Self::UnlinkedSubjects { .. } => Severity::Error,
            Self::UnlabelledThings { .. } | Self::UnknownSiteAddress { .. } => {
                Severity::Info
            },
            _ => Severity::Warning,
        }
    }

    /// The source file the issue is about, when there is one.
    pub fn file(&self) -> Option<&str> {
        match self {
            Self::CollidingDataRoute { second: file, .. } |
            Self::OmittedMenuPage { page: file } |
            Self::ClaimedPageAddress { dropped: file, .. } |
            Self::ClaimedPageAlias { path: file, .. } |
            Self::MovedPage { kept: file, .. } |
            Self::StatedParent { path: file, .. } |
            Self::ReservedPageAddress { path: file, .. } |
            Self::ClaimedTabAddress { path: file, .. } |
            Self::UnusableHint { file, .. } |
            Self::DuplicateOntologyDeclaration { second: file, .. } |
            Self::DuplicateSpecificationTarget { source: file, .. } |
            Self::TooManyDefiningOntologies { file, .. } |
            Self::UndeclaredOntology { file, .. } |
            Self::AmbiguousOntologyMembership { file, .. } |
            Self::InvalidEdition { file, .. } |
            Self::UnreadableHints { file, .. } |
            Self::OmittedSubjects { file, .. } |
            Self::UnlistedTerms { file, .. } => Some(file),
            Self::CompetingProjects { files } => {
                files.first().map(String::as_str)
            },
            Self::DuplicateSpecificationRoute { .. } |
            Self::InvalidOmittedChapter { .. } |
            Self::InvalidChapterDeclaration { .. } |
            Self::EmptyChapter { .. } |
            Self::MisplacedWebsiteAddress { .. } |
            Self::MissingSiteTitle { .. } |
            Self::UnusableOrganizationUmbrella { .. } |
            Self::UnlinkedSubjects { .. } |
            Self::LimitedThings(_) |
            Self::UnlabelledThings { .. } |
            Self::OmittedPages { .. } |
            Self::GroupedPdfFailed { .. } |
            Self::UnknownSiteAddress { .. } => None,
        }
    }

    /// The declaration the issue is about, which it is reported against
    /// instead of the website target.
    pub fn declaration(&self) -> Option<&NamedNode> {
        match self {
            Self::InvalidChapterDeclaration { declaration, .. } |
            Self::EmptyChapter { declaration } |
            Self::MisplacedWebsiteAddress { target: declaration, .. } => {
                Some(declaration)
            },
            _ => None,
        }
    }

    fn suggestion(&self) -> &'static str {
        match self {
            Self::CollidingDataRoute { .. } => {
                "Give one file a ga:permalink, or its ontology a ga:slug, in \
                 the site overlay"
            },
            Self::DuplicateOntologyDeclaration { .. } => {
                "Declare each owl:Ontology in one file; let the other files' \
                 terms name it with rdfs:isDefinedBy"
            },
            Self::DuplicateSpecificationTarget { .. } => {
                "Remove one of the specification targets"
            },
            Self::DuplicateSpecificationRoute { .. } => {
                "Give each published specification its own ga:slug"
            },
            Self::InvalidOmittedChapter { .. } => {
                "ga:omitChapter accepts ga:DocumentationChapter, \
                 ga:UseCasesChapter, ga:CodeChapter, ga:DataChapter or \
                 ga:RepositoryChapter"
            },
            Self::InvalidChapterDeclaration { .. } => {
                "Give each chapter one rdfs:label, ga:chapterRoute and \
                 ga:sectionOrder, and each of its sections one rdfs:label, \
                 ga:sectionOf and the ga:sectionPath of its pages"
            },
            Self::EmptyChapter { .. } => {
                "Name the folder or file of the chapter's pages with \
                 ga:sectionPath on one of its sections"
            },
            Self::MisplacedWebsiteAddress { .. } => {
                "State the address of the website with ga:publicationUrl, on \
                 its target or its project"
            },
            Self::UnusableHint { .. } => "Correct or remove the statement",
            Self::UnreadableHints { .. } => {
                "Correct the file, or leave it out with a .grapharchignore file"
            },
            Self::CompetingProjects { .. } => {
                "Name the definitions of the website with ga:definitions on a \
                 ga:Project in .grapharch/grapharch.ttl"
            },
            Self::MissingSiteTitle { .. } => {
                "Give the project or its target a dct:title"
            },
            Self::TooManyDefiningOntologies { .. } => {
                "Split the file so its terms name fewer defining ontologies"
            },
            Self::UndeclaredOntology { .. } => {
                "Collect the file that declares the ontology, or correct the \
                 rdfs:isDefinedBy links"
            },
            Self::AmbiguousOntologyMembership { .. } => {
                "Let the file's terms name one defining ontology, or declare \
                 the file's own owl:Ontology"
            },
            Self::OmittedSubjects { limit, .. } => limit.suggestion(),
            Self::UnlistedTerms { .. } => {
                "Link to such a term on its own page, not on its file's page"
            },
            Self::UnlinkedSubjects { .. } => {
                "Leave files whose subjects need no pages out with \
                 ga:excludeSourcePath or ga:excludeSourcePattern"
            },
            Self::LimitedThings(limit) => limit.suggestion(),
            Self::UnlabelledThings { .. } => {
                "Give each of them an rdfs:label or skos:prefLabel"
            },
            Self::OmittedPages { .. } => {
                "Leave pages out with a .grapharchignore file, \
                 ga:excludeSourcePath or ga:excludeSourcePattern, or publish \
                 parts of the repository as websites of their own"
            },
            Self::OmittedMenuPage { .. } => {
                "Correct the file, which has an issue of its own"
            },
            Self::UnusableOrganizationUmbrella { .. } => {
                "Correct the umbrella in .grapharch/families.ttl of the root \
                 repository that ga:familiesRepository names, else of the \
                 .github repository of the organization; its addresses and \
                 images must be absolute"
            },
            Self::MovedPage { .. } => {
                "Rename the file, or give its page a permalink, if the \
                 generated page should have the address"
            },
            Self::StatedParent { problem: ParentProblem::Beneath, .. } => {
                "Remove the parent of one of the pages"
            },
            Self::StatedParent {
                problem: ParentProblem::Several(_), ..
            } => "Give the parent page a title of its own",
            Self::StatedParent { .. } => {
                "Write the title of the parent page as that page has it"
            },
            Self::ReservedPageAddress { .. } => {
                "Rename the file, or give its page a permalink"
            },
            Self::ClaimedTabAddress { .. } => {
                "Rename the tab, or the page that has the address"
            },
            Self::ClaimedPageAlias { .. } => {
                "Remove the alias, or rename the page that has the address"
            },
            Self::ClaimedPageAddress { .. } => {
                "Rename or remove one of the two files, or give one of them a \
                 permalink of its own"
            },
            Self::InvalidEdition { .. } => {
                "State one ga:edition of lowercase letters and digits in \
                 hyphen-separated words, or default"
            },
            Self::GroupedPdfFailed { .. } => {
                "Group fewer ontologies with ga:pdfGranularity or \
                 ga:pdfTermBound"
            },
            Self::UnknownSiteAddress { .. } => {
                "State the address with --site-url, or with ga:publicationUrl \
                 on the project or its website target"
            },
        }
    }

    /// The quality issue, reported against `reference`.
    pub fn diagnostic(&self, reference: &NamedNode) -> Diagnostic {
        let mut diagnostic = Diagnostic::new(
            self.severity(),
            self.code(),
            self.to_string(),
            reference.as_str(),
        )
        .suggest(self.suggestion());
        if let Some(file) = self.file() {
            diagnostic =
                diagnostic.at(crate::diagnostics::SourceLocation::file(file));
        }
        diagnostic
    }

    /// Log the issue and keep its facts for the quality report.
    fn quads(&self, reference: &NamedNode) -> Result<Vec<Quad>> {
        let diagnostic = self.diagnostic(reference);
        if self.severity() == Severity::Info {
            tracing::info!(code = self.code(), "{self}");
        } else {
            tracing::warn!(code = self.code(), "{self}");
        }
        let id = identity("site-issue", &[
            reference.as_str(),
            self.code(),
            &diagnostic.message,
        ]);
        QualityResult::new(id, &diagnostic).quads(&GraphName::DefaultGraph)
    }

    /// Record `issues`, each about its reference, as quality issues of
    /// `project`'s next revision.
    pub async fn record(
        recorder: IssueRecorder,
        issues: &[(Self, NamedNode)],
        dataset: &crate::dataset::Dataset,
        writer: &GraphWriter,
        project: &str,
    ) -> Result<()> {
        if issues.is_empty() {
            return Ok(());
        }
        let snapshot = dataset.snapshot_for(project).await?;
        let mut stream = writer
            .begin_stage(
                project,
                recorder.processor(),
                project,
                snapshot.as_str(),
                Stage::Document,
            )
            .await?;
        let result: Result<()> = async {
            for (issue, reference) in issues {
                for quad in issue.quads(reference)? {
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

impl fmt::Display for SiteIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |ontologies: &[NamedNode]| {
            ontologies
                .iter()
                .map(|ontology| format!("<{}>", ontology.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Self::UnusableHint { file, property, reason } => {
                write!(
                    formatter,
                    "the {property} in {file} is not used: {reason}"
                )
            },
            Self::OmittedSubjects {
                file,
                limit,
                shown,
                omitted,
                listed,
                ..
            } => {
                write!(formatter, "{file} has {} subjects; ", {
                    shown + omitted + listed
                })?;
                if *listed > 0 {
                    write!(formatter, "{listed} have pages of their own, ")?;
                }
                write!(
                    formatter,
                    "{shown} are documented and {omitted} are not, because \
                     {limit}"
                )
            },
            Self::UnlistedTerms { file, listed, unlisted } => {
                write!(
                    formatter,
                    "{file} has {} terms, all documented; the list on its \
                     page has room for {listed} of them and not for the other \
                     {unlisted}",
                    listed + unlisted
                )
            },
            Self::UnlabelledThings { class, things, example } => {
                write!(
                    formatter,
                    "{things} {} no English or language-neutral label, such \
                     as {example}; an identifier or the last part of the IRI \
                     names each",
                    if *things == 1 {
                        format!("thing of the class {class} has")
                    } else {
                        format!("things of the class {class} have")
                    }
                )
            },
            Self::UnlinkedSubjects { linked, unlinked } => {
                write!(
                    formatter,
                    "the RDF files have {} subjects; links lead to {linked} \
                     of them and not to the other {unlinked}, because one \
                     website links at most {linked}",
                    linked + unlinked
                )
            },
            Self::LimitedThings(limit) => write!(formatter, "{limit}"),
            Self::OmittedPages { published, omitted, first } => {
                write!(
                    formatter,
                    "the website has room for {published} pages; {omitted} \
                     pages are not published, the first of them {first}"
                )
            },
            Self::OmittedMenuPage { page } => {
                write!(
                    formatter,
                    "the menu leaves out {page}, because the file could not \
                     be read"
                )
            },
            Self::UnusableOrganizationUmbrella {
                organization,
                root,
                reason,
            } => {
                write!(formatter, "the umbrella of {organization}")?;
                if let Some(root) = root {
                    write!(
                        formatter,
                        " in .grapharch/families.ttl of {}",
                        root.as_str()
                    )?;
                }
                write!(
                    formatter,
                    " is not used, and its name is above the header instead: \
                     {reason}"
                )
            },
            Self::MovedPage { title, route, moved, kept } => {
                write!(
                    formatter,
                    "the generated page {title:?} is published at /{moved}, \
                     because {kept} has its address: /{route}"
                )
            },
            Self::StatedParent { path, parent, problem } => {
                write!(
                    formatter,
                    "{path} names the parent {parent:?}, but {problem}"
                )
            },
            Self::ReservedPageAddress { path, file } => {
                write!(
                    formatter,
                    "{path} is not published, because the website has a file \
                     of its own at its address: /{file}"
                )
            },
            Self::ClaimedTabAddress { path, route, kept } => {
                write!(
                    formatter,
                    "the tabs of {path} have no addresses of their own, \
                     because {} has one of them: /{route}",
                    kept.as_deref().unwrap_or("a file of the website")
                )
            },
            Self::ClaimedPageAlias { alias, path } => {
                write!(
                    formatter,
                    "the address /{alias} does not redirect to {path}, \
                     because a page has it, the website has a file there, or \
                     another page redirects from it"
                )
            },
            Self::ClaimedPageAddress { dropped, kept, route, same_case } => {
                write!(
                    formatter,
                    "{dropped} is not published, because {kept} has the same \
                     address{}: /{route}",
                    if *same_case {
                        ""
                    } else {
                        ", apart from upper and lower case"
                    }
                )
            },
            Self::InvalidEdition { file, value } => {
                write!(
                    formatter,
                    "the ga:edition {value} in {file} is not used, because it \
                     cannot be part of a file name"
                )
            },
            Self::GroupedPdfFailed { group, reason } => {
                write!(
                    formatter,
                    "the grouped PDF {group} is not published, because \
                     {reason}; its ontologies have PDFs of their own"
                )
            },
            Self::UnknownSiteAddress { reason } => {
                write!(
                    formatter,
                    "the website has no social cards, canonical links or \
                     sitemap, because its public address is not known: \
                     {reason}"
                )
            },
            Self::CollidingDataRoute { route, first, second, fallback } => {
                write!(
                    formatter,
                    "{first} and {second} would both be published at {route}; \
                     {second} is published at {fallback}"
                )
            },
            Self::DuplicateOntologyDeclaration { ontology, first, second } => {
                write!(
                    formatter,
                    "<{}> is declared by {first} and {second}; {first} \
                     declares it",
                    ontology.as_str()
                )
            },
            Self::DuplicateSpecificationTarget { source, kept, dropped } => {
                write!(
                    formatter,
                    "two specification targets document {source}; the one at \
                     {kept} is kept and the one at {dropped} is skipped"
                )
            },
            Self::DuplicateSpecificationRoute { slug, kept, dropped } => {
                write!(
                    formatter,
                    "published specifications <{}> and <{}> share the slug \
                     {slug:?}; <{}> is listed and <{}> is skipped",
                    kept.as_str(),
                    dropped.as_str(),
                    kept.as_str(),
                    dropped.as_str()
                )
            },
            Self::InvalidOmittedChapter { value } => {
                write!(
                    formatter,
                    "ga:omitChapter {value} names no omittable chapter; it is \
                     ignored"
                )
            },
            Self::InvalidChapterDeclaration { declaration, problem } => {
                write!(
                    formatter,
                    "chapter declaration <{}>: {problem}",
                    declaration.as_str()
                )
            },
            Self::EmptyChapter { declaration } => {
                write!(
                    formatter,
                    "chapter <{}> has no section with pages; it is omitted",
                    declaration.as_str()
                )
            },
            Self::MisplacedWebsiteAddress { target, property, value } => {
                write!(
                    formatter,
                    "website target <{}> states its address with \
                     ga:{property} {value}, a property of specifications; it \
                     is not used for the website",
                    target.as_str()
                )
            },
            Self::UnreadableHints { reason, .. } => {
                write!(
                    formatter,
                    "what this file states about the website is not used, \
                     because it cannot be read: {reason}"
                )
            },
            Self::CompetingProjects { files } => {
                write!(
                    formatter,
                    "{} each declare a ga:Project, and nothing says which one \
                     the website documents; none of them is used",
                    files.join(" and ")
                )
            },
            Self::MissingSiteTitle { fallback } => {
                write!(
                    formatter,
                    "the project and target declare no dct:title to name the \
                     publisher of generated specifications; \"{fallback}\" is \
                     used"
                )
            },
            Self::TooManyDefiningOntologies { file, kept } => {
                write!(
                    formatter,
                    "{file} names more than {kept} defining ontologies; the \
                     first {kept} are used"
                )
            },
            Self::UndeclaredOntology { ontologies, .. } => {
                write!(
                    formatter,
                    "terms of this file are rdfs:isDefinedBy {}, which no \
                     collected file declares as an owl:Ontology",
                    list(ontologies)
                )
            },
            Self::AmbiguousOntologyMembership { ontologies, .. } => {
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
