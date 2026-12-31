//! What is wrong with the use cases, reported without failing the build.
use {
    super::{facts::Facts, kind::Kind},
    anyhow::Result,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        writer::ContributionStream,
    },
    grapharch_documentor_support::object_pages::routes::Address,
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// Most issues of one kind that are listed; the rest are counted.
const MAX_LISTED: usize = 50;
/// Most issues about an EKGID that are listed, each with its file: the
/// first report of a repository names every identifier to replace.
const MAX_LISTED_EKGIDS: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Problem {
    SlugCollision,
    AddressTaken,
    UnknownParent,
    ParentCycle,
    SeveralParents,
    UnknownUser,
    NoStereotype,
    UnknownStereotype,
    UnknownProfile,
    ProfileAsText,
    NoLabel,
    NoDescription,
    StoryNoPersona,
    StoryNoOutcome,
    StoryUnrelatedOutcome,
    StoryUnclearContribution,
    StoryWithoutUseCase,
    StorySeveralUseCases,
    UnknownStoryUseCase,
    DocumentLink,
    PartsOnOnePage,
    ElementsLeftOut,
    ThingsLeftOut,
    PageTooLong,
    EkgidMissing,
    EkgidWrong,
    EkgidDuplicate,
}

impl Problem {
    fn code(self) -> &'static str {
        match self {
            Self::SlugCollision => "use-case-slug-collision",
            Self::AddressTaken => "use-case-address-taken",
            Self::UnknownParent => "use-case-unknown-parent",
            Self::ParentCycle => "use-case-parent-cycle",
            Self::SeveralParents => "use-case-several-parents",
            Self::UnknownUser => "use-case-unknown-dependency",
            Self::NoStereotype => "use-case-without-stereotype",
            Self::UnknownStereotype => "use-case-unknown-stereotype",
            Self::UnknownProfile => "use-case-unknown-profile",
            Self::ProfileAsText => "use-case-profile-as-text",
            Self::NoLabel => "use-case-without-label",
            Self::NoDescription => "use-case-without-description",
            Self::StoryNoPersona => "story-without-persona",
            Self::StoryNoOutcome => "story-without-outcome",
            Self::StoryUnrelatedOutcome => "story-unrelated-outcome",
            Self::StoryUnclearContribution => "story-unclear-contribution",
            Self::StoryWithoutUseCase => "story-without-use-case",
            Self::StorySeveralUseCases => "story-several-use-cases",
            Self::UnknownStoryUseCase => "story-unknown-use-case",
            Self::DocumentLink => "use-case-document-link",
            Self::PartsOnOnePage => "use-case-parts-on-one-page",
            Self::ElementsLeftOut => "data-elements-left-out",
            Self::ThingsLeftOut => "use-case-pages-left-out",
            Self::PageTooLong => "use-case-page-too-long",
            Self::EkgidMissing => "ekgid-missing",
            Self::EkgidWrong => "ekgid-wrong",
            Self::EkgidDuplicate => "ekgid-duplicate",
        }
    }

    fn severity(self) -> Severity {
        match self {
            Self::NoDescription |
            Self::StoryNoPersona |
            Self::StoryNoOutcome |
            Self::NoStereotype |
            Self::SeveralParents |
            Self::PartsOnOnePage |
            Self::StorySeveralUseCases => Severity::Info,
            Self::ThingsLeftOut |
            Self::EkgidMissing |
            Self::EkgidWrong |
            Self::EkgidDuplicate => Severity::Error,
            _ => Severity::Warning,
        }
    }

    fn suggestion(self) -> &'static str {
        match self {
            Self::SlugCollision => "Give each its own annotation:slug",
            Self::AddressTaken => {
                "Give it another annotation:slug, or move the authored page"
            },
            Self::UnknownParent => {
                "Collect the file that defines the parent, or correct uc:partOf"
            },
            Self::ParentCycle => "Remove one uc:partOf of the cycle",
            Self::SeveralParents => "State one uc:partOf",
            Self::UnknownUser => {
                "Collect the file that defines the use case, or correct \
                 uc:usedIn"
            },
            Self::NoStereotype => "Give the use case a uc:hasStereoType",
            Self::UnknownStereotype => {
                "Collect the file that defines the stereotype, or correct \
                 uc:hasStereoType or outcome:stereotype"
            },
            Self::UnknownProfile => {
                "Collect the file that describes the profile, or correct \
                 artgov:applicationProfile"
            },
            Self::ProfileAsText => {
                "Name the profile or the standard by its IRI"
            },
            Self::NoLabel => "Give it an rdfs:label",
            Self::NoDescription => {
                "Describe it with annotation:markdownDescription or \
                 rdfs:comment"
            },
            Self::StoryNoPersona => "Name who wants it with story:playedBy",
            Self::StoryNoOutcome => {
                "Name what it helps achieve with story:outcomeContribution or \
                 story:contributesTo"
            },
            Self::StoryUnrelatedOutcome => {
                "Name an outcome of the use case of the story or of one above \
                 it, or state the outcome there with outcome:hasOutcome"
            },
            Self::StoryUnclearContribution => {
                "Give the contribution one outcome:targetOutcome, and one \
                 short outcome:soThat for each language, without \"so that\", \
                 a capital and a full stop"
            },
            Self::StoryWithoutUseCase => {
                "Name the use case it belongs to with story:partOfUseCase"
            },
            Self::StorySeveralUseCases => {
                "State one story:partOfUseCase, and uc:usedIn for the others"
            },
            Self::UnknownStoryUseCase => {
                "Collect the file that defines the use case, or correct \
                 story:partOfUseCase"
            },
            Self::PartsOnOnePage => {
                "Publish fewer use cases, stories or data elements in one \
                 website to give each part a page"
            },
            Self::ThingsLeftOut => "Publish the use cases in several websites",
            Self::ElementsLeftOut => {
                "Publish the data elements in several websites, or shorten the \
                 value"
            },
            Self::PageTooLong => {
                "Shorten the longest texts and queries that the page shows"
            },
            Self::DocumentLink => {
                "Link to a file of the repository or a page of the website"
            },
            Self::EkgidMissing => {
                "Make it the subject of a new EKGID, which `grapharch ekgid` \
                 prints"
            },
            Self::EkgidWrong => {
                "Replace the identifier by a new EKGID in every file that \
                 names it; `grapharch ekgid` prints one"
            },
            Self::EkgidDuplicate => {
                "Keep the EKGID for one of them and give each other one a new \
                 EKGID, which `grapharch ekgid` prints; state the type of a \
                 thing in one file only"
            },
        }
    }

    /// Most issues of this kind that are listed.
    fn listed(self) -> usize {
        match self {
            Self::EkgidMissing | Self::EkgidWrong | Self::EkgidDuplicate => {
                MAX_LISTED_EKGIDS
            },
            _ => MAX_LISTED,
        }
    }
}

/// One issue: what it is about, the file it is in when one file has it, and
/// what is wrong.
struct Found {
    about:   NamedNode,
    file:    Option<String>,
    message: String,
}

/// The issues found while the pages are written.
#[derive(Default)]
pub(super) struct Issues {
    // bounded: `Problem::listed` per problem.
    found: BTreeMap<Problem, (Vec<Found>, usize)>,
}

impl Issues {
    pub(super) fn add(
        &mut self,
        problem: Problem,
        about: &NamedNode,
        message: String,
    ) {
        self.record(problem, Found {
            about: about.clone(),
            file: None,
            message,
        });
    }

    /// Report a problem that the source file `file` has.
    pub(super) fn add_in(
        &mut self,
        problem: Problem,
        about: &NamedNode,
        file: &str,
        message: String,
    ) {
        self.record(problem, Found {
            about: about.clone(),
            file: Some(file.to_owned()),
            message,
        });
    }

    fn record(&mut self, problem: Problem, found: Found) {
        let (listed, count) = self.found.entry(problem).or_default();
        *count += 1;
        if listed.len() < problem.listed() {
            listed.push(found);
        }
    }

    /// Whether nothing is wrong.
    pub(super) fn is_empty(&self) -> bool { self.found.is_empty() }

    /// Report that only the first `shown` things of `kind`, of `count`, have
    /// a page.
    pub(super) fn no_room(
        &mut self,
        project: &NamedNode,
        kind: Kind,
        shown: usize,
        count: usize,
    ) {
        self.add(
            Problem::ThingsLeftOut,
            project,
            format!(
                "{} of the {count} {} have no page, because the website has \
                 no room for them: the first {shown}, in the order of their \
                 IRIs, have one",
                count - shown,
                kind.plural()
            ),
        );
    }

    /// Report what already had the address that `title` wanted.
    pub(super) fn address(
        &mut self,
        facts: &Facts,
        iri: &NamedNode,
        title: &str,
        address: &Address,
        several: &str,
    ) {
        let route = &address.route;
        if let Some((path, wanted)) = &address.page {
            self.add(
                Problem::AddressTaken,
                iri,
                format!(
                    "{title:?} is at {route} and not at {wanted}, because \
                     {path} has that address or that of one of its parts"
                ),
            );
        } else if let Some(owner) = &address.thing {
            self.add(
                Problem::SlugCollision,
                iri,
                format!(
                    "{several}{:?} and {title:?} have the same address; \
                     {title:?} is at {route}",
                    facts.title(owner)
                ),
            );
        }
    }

    /// Report a stereotype or a profile, as `what` says, that no collected
    /// file describes: it has only the name in its IRI.
    pub(super) fn undescribed(
        &mut self,
        problem: Problem,
        what: &str,
        iri: &NamedNode,
        count: usize,
        (one, many): (&str, &str),
    ) {
        self.add(
            problem,
            iri,
            format!(
                "{count} {} the {what} {}, which no collected file describes",
                if count == 1 {
                    format!("{one} has")
                } else {
                    format!("{many} have")
                },
                iri.as_str()
            ),
        );
    }

    pub(super) async fn write(
        &self,
        stream: &mut ContributionStream,
        project: &NamedNode,
        processor: &str,
    ) -> Result<()> {
        let observer = Observer {
            project: project.as_str(),
            processor,
            source: project.as_str(),
        };
        for (problem, (listed, count)) in &self.found {
            for Found { about, file, message } in listed {
                let mut issue = Diagnostic::new(
                    problem.severity(),
                    problem.code(),
                    message.clone(),
                    about.as_str(),
                )
                .suggest(problem.suggestion());
                if let Some(file) = file {
                    issue = issue.at(SourceLocation::file(file));
                }
                observer.contribute(stream, about, issue).await?;
            }
            if *count > listed.len() {
                observer
                    .contribute(
                        stream,
                        project,
                        Diagnostic::new(
                            problem.severity(),
                            problem.code(),
                            format!(
                                "{} more issues of this kind are not listed",
                                count - listed.len()
                            ),
                            project.as_str(),
                        )
                        .suggest(problem.suggestion()),
                    )
                    .await?;
            }
        }
        Ok(())
    }
}
