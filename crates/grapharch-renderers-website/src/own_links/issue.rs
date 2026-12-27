//! What a build says about links to its own address that lead nowhere.
use {
    super::beside::SeparateFolder,
    grapharch_core::diagnostics::{Diagnostic, Severity, SourceLocation},
    oxrdf::NamedNode,
};

const CODE: &str = "own-address-not-found";

/// Why an address leads nowhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Problem {
    /// The build has no such folder or file, a path below the website's root.
    Missing(String),
    /// The page is there and has no such heading.
    Heading,
    /// The target that has the address could not be built.
    Unbuilt(NamedNode),
}

/// The links that lead to one such address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DeadAddress {
    address: String,
    problem: Problem,
    /// The source of the first page with such a link.
    source:  String,
    links:   usize,
}

impl DeadAddress {
    /// An address that no link is counted for yet.
    pub(super) fn new(address: String, problem: Problem, source: &str) -> Self {
        Self {
            address,
            problem,
            source: source.to_owned(),
            links: 0,
        }
    }

    pub(super) fn count(&mut self) { self.links += 1; }

    fn message(&self) -> String {
        let links = match self.links {
            1 => "1 link leads there".to_owned(),
            links => format!("{links} different links lead there"),
        };
        let address = &self.address;
        match &self.problem {
            Problem::Missing(_) => {
                format!(
                    "{address}, which is an address of this website, is not \
                     in the build; {links}"
                )
            },
            Problem::Heading => {
                format!(
                    "{address}, which is an address of this website, names a \
                     heading that the page does not have; {links}"
                )
            },
            Problem::Unbuilt(target) => {
                format!(
                    "{address}, which is an address of this website, belongs \
                     to the target {target}, which was not built; {links}"
                )
            },
        }
    }

    fn suggestion(&self) -> String {
        match &self.problem {
            Problem::Missing(path) => {
                format!(
                    "Correct the links or, if something else than this build \
                     publishes {path}, state ga:{} {path:?} on the ga:Project \
                     in the project's own definitions",
                    SeparateFolder::PROPERTY
                )
            },
            Problem::Heading => {
                "Point the link at a heading of that page".to_owned()
            },
            Problem::Unbuilt(_) => {
                "Correct the error that stopped the target; the link needs no \
                 change"
                    .to_owned()
            },
        }
    }

    /// The quality issue. The links stay as they are, so it is a warning.
    pub(super) fn diagnostic(&self) -> Diagnostic {
        Diagnostic::new(
            Severity::Warning,
            CODE,
            self.message(),
            &self.address,
        )
        .at(SourceLocation::file(&self.source))
        .suggest(self.suggestion())
    }
}
