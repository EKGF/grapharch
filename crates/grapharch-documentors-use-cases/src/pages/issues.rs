//! What is wrong with the use cases, reported without failing the build.
use {
    super::{facts::Facts, kind::Kind, routes::Address},
    anyhow::Result,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// Most issues of one kind that are listed; the rest are counted.
const MAX_LISTED: usize = 50;
/// Most files with retired terms that are named: each is a file to change,
/// and the report has room for them.
const MAX_RETIRED: usize = 500;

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
    RetiredTerm,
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
            Self::RetiredTerm => "use-case-retired-term",
        }
    }

    fn most_listed(self) -> usize {
        match self {
            Self::RetiredTerm => MAX_RETIRED,
            _ => MAX_LISTED,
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
            Self::ThingsLeftOut => Severity::Error,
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
            Self::RetiredTerm => {
                "Replace each term with the one named after it"
            },
            Self::DocumentLink => {
                "Link to a file of the repository or a page of the website"
            },
        }
    }
}

/// The issues found while the pages are written.
#[derive(Default)]
pub(super) struct Issues {
    // bounded: `Problem::most_listed` per problem.
    found: BTreeMap<Problem, (Vec<(NamedNode, String)>, usize)>,
}

impl Issues {
    pub(super) fn add(
        &mut self,
        problem: Problem,
        about: &NamedNode,
        message: String,
    ) {
        let (listed, count) = self.found.entry(problem).or_default();
        *count += 1;
        if listed.len() < problem.most_listed() {
            listed.push((about.clone(), message));
        }
    }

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

    /// Report a stereotype no collected file describes, which leaves what
    /// has it with only the name in its IRI.
    pub(super) fn unknown_stereotype(
        &mut self,
        stereotype: &NamedNode,
        count: usize,
        (one, many): (&str, &str),
    ) {
        self.add(
            Problem::UnknownStereotype,
            stereotype,
            format!(
                "{count} {} the stereotype {}, which no collected file \
                 describes",
                if count == 1 {
                    format!("{one} has")
                } else {
                    format!("{many} have")
                },
                stereotype.as_str()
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
            for (about, message) in listed {
                observer
                    .contribute(
                        stream,
                        about,
                        Diagnostic::new(
                            problem.severity(),
                            problem.code(),
                            message.clone(),
                            about.as_str(),
                        )
                        .suggest(problem.suggestion()),
                    )
                    .await?;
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
