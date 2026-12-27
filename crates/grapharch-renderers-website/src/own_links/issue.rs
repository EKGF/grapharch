//! What a build says about links to its own address that lead nowhere.
use {
    super::beside::SeparateFolder,
    grapharch_core::diagnostics::{Diagnostic, Severity, SourceLocation},
    grapharch_render_engine::later_links::LinkOrigin,
    oxrdf::NamedNode,
    std::{borrow::Cow, collections::BTreeSet},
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
    /// The first page with such a link.
    place:   Option<SourceLocation>,
    /// How many different links the pages have.
    links:   usize,
    /// What else has one, such as the header.
    // bounded: the kinds of link that definitions state.
    stated: BTreeSet<Cow<'static, str>>,
}

impl DeadAddress {
    /// An address that no link is counted for yet.
    pub(super) fn new(address: String, problem: Problem) -> Self {
        Self {
            address,
            problem,
            place: None,
            links: 0,
            stated: BTreeSet::new(),
        }
    }

    pub(super) fn count(&mut self, origin: LinkOrigin) {
        match origin {
            LinkOrigin::Page(place) => {
                self.links += 1;
                self.place.get_or_insert(place);
            },
            LinkOrigin::Definitions(kind) => {
                self.stated.insert(kind);
            },
        }
    }

    /// What leads to the address.
    fn sources(&self) -> String {
        let mut sources = Vec::new(); // bounded: `stated` and one more.
        match self.links {
            0 => {},
            1 => sources.push("1 link".to_owned()),
            links => sources.push(format!("{links} different links")),
        }
        sources.extend(self.stated.iter().map(|kind| format!("a {kind}")));
        let verb = if self.links < 2 && sources.len() == 1 {
            "leads"
        } else {
            "lead"
        };
        let last = sources.pop().unwrap_or_default();
        if sources.is_empty() {
            format!("{last} {verb} there")
        } else {
            format!("{} and {last} {verb} there", sources.join(", "))
        }
    }

    fn message(&self) -> String {
        let links = self.sources();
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
        let issue = Diagnostic::new(
            Severity::Warning,
            CODE,
            self.message(),
            &self.address,
        )
        .suggest(self.suggestion());
        match &self.place {
            Some(place) => issue.at(place.clone()),
            None => issue,
        }
    }
}
