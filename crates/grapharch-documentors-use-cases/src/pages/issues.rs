//! What is wrong with the use cases, reported without failing the build.
use {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Problem {
    SlugCollision,
    UnknownParent,
    ParentCycle,
    SeveralParents,
    UnknownUser,
    NoStereotype,
    NoLabel,
    NoDescription,
    StoryNoDescription,
    StoryWithoutUseCase,
    UnknownStoryUseCase,
    DocumentLink,
}

impl Problem {
    fn code(self) -> &'static str {
        match self {
            Self::SlugCollision => "use-case-slug-collision",
            Self::UnknownParent => "use-case-unknown-parent",
            Self::ParentCycle => "use-case-parent-cycle",
            Self::SeveralParents => "use-case-several-parents",
            Self::UnknownUser => "use-case-unknown-dependency",
            Self::NoStereotype => "use-case-without-stereotype",
            Self::NoLabel => "use-case-without-label",
            Self::NoDescription => "use-case-without-description",
            Self::StoryNoDescription => "story-without-description",
            Self::StoryWithoutUseCase => "story-without-use-case",
            Self::UnknownStoryUseCase => "story-unknown-use-case",
            Self::DocumentLink => "use-case-document-link",
        }
    }

    fn severity(self) -> Severity {
        match self {
            Self::NoDescription |
            Self::StoryNoDescription |
            Self::NoStereotype |
            Self::SeveralParents => Severity::Info,
            _ => Severity::Warning,
        }
    }

    fn suggestion(self) -> &'static str {
        match self {
            Self::SlugCollision => "Give each its own api:slug",
            Self::UnknownParent => {
                "Collect the file that defines the parent, or correct \
                 uc:isPartOf"
            },
            Self::ParentCycle => "Remove one uc:isPartOf of the cycle",
            Self::SeveralParents => "State one uc:isPartOf",
            Self::UnknownUser => {
                "Collect the file that defines the use case, or correct \
                 uc:isUsedIn"
            },
            Self::NoStereotype => "Give the use case a uc:hasStereoType",
            Self::NoLabel => "Give it an rdfs:label",
            Self::NoDescription | Self::StoryNoDescription => {
                "Describe it with annotation:markdownDescription or \
                 rdfs:comment"
            },
            Self::StoryWithoutUseCase => {
                "Name the use case it belongs to with uc:usedIn"
            },
            Self::UnknownStoryUseCase => {
                "Collect the file that defines the use case, or correct \
                 uc:usedIn"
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
    // bounded: MAX_LISTED per problem.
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
        if listed.len() < MAX_LISTED {
            listed.push((about.clone(), message));
        }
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
