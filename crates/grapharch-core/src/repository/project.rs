//! What a build calls the project of a repository whose definitions do not
//! name one.
use {
    super::forge::ForgeRepository,
    oxrdf::NamedNode,
    percent_encoding::{
        AsciiSet,
        NON_ALPHANUMERIC,
        percent_decode_str,
        percent_encode,
    },
    std::fmt,
    url::Url,
};

const PREFIX: &str = "urn:grapharch:project:";
/// The projects that a build names itself, because no definitions do: after
/// the repository, or after an MkDocs or mdBook configuration.
const INFERRED: [&str; 3] = [
    PREFIX,
    "urn:grapharch:mkdocs-project:",
    "urn:grapharch:mdbook-project:",
];
/// The project of a repository without a remote.
const LOCAL: &str = "local";
/// What stays as it is in one segment of the name.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// `urn:grapharch:project:<owner>/<name>`: the same in every checkout of one
/// repository, whatever its directory and however its remote is written.
///
/// It is made of the path of the remote only, so the user, password, query
/// and fragment of a URL, any of which can hold a token, are never in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectIri(NamedNode);

impl ProjectIri {
    /// The project of the repository at `remote`.
    pub fn of_remote(remote: &Url) -> Self {
        let path = remote.path().trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let name = path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(|segment| {
                let segment: Vec<u8> = percent_decode_str(segment).collect();
                percent_encode(&segment, SEGMENT).to_string()
            })
            .collect::<Vec<_>>() // bounded: one URL path.
            .join("/");
        Self::named(if name.is_empty() { LOCAL } else { &name })
    }

    /// The project of a repository that has no remote.
    pub fn local() -> Self { Self::named(LOCAL) }

    /// Whether a build made up the name of `project`, which no definitions
    /// declare.
    pub fn is_inferred(project: &NamedNode) -> bool {
        INFERRED
            .iter()
            .any(|prefix| project.as_str().starts_with(prefix))
    }

    fn named(name: &str) -> Self {
        Self(NamedNode::new_unchecked(format!(
            "{PREFIX}{name}"
        )))
    }

    pub fn as_str(&self) -> &str { self.0.as_str() }
}

impl From<&ForgeRepository> for ProjectIri {
    fn from(repository: &ForgeRepository) -> Self {
        Self::of_remote(&repository.web_url())
    }
}

impl From<ProjectIri> for NamedNode {
    fn from(project: ProjectIri) -> Self { project.0 }
}

impl fmt::Display for ProjectIri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use {super::ProjectIri, oxrdf::NamedNode, url::Url};

    fn project(remote: &str) -> String {
        let project = ProjectIri::of_remote(&Url::parse(remote).unwrap());
        NamedNode::new(project.as_str()).unwrap().into_string()
    }

    #[test]
    fn a_project_is_named_by_the_path_of_its_remote_alone() {
        for remote in [
            "https://github.com/EKGF/grapharch",
            "https://github.com/EKGF/grapharch.git",
            "https://github.com/EKGF/grapharch/",
            "ssh://git@github.com/EKGF/grapharch.git",
            "https://user:SECRET@github.com/EKGF/grapharch.git",
            "https://SECRET@github.com/EKGF/grapharch.git",
            "https://git.example.org:8443//EKGF/grapharch.git?token=SECRET",
            "https://git.example.org/EKGF/grapharch#SECRET",
        ] {
            assert_eq!(
                project(remote),
                "urn:grapharch:project:EKGF/grapharch",
                "{remote}"
            );
        }
        assert_eq!(
            project("https://git.example.org/a/b/c|d%é.git"),
            "urn:grapharch:project:a/b/c%7Cd%25%C3%A9"
        );
        assert_eq!(
            project("https://git.example.org/"),
            ProjectIri::local().as_str()
        );
        assert_eq!(
            ProjectIri::local().as_str(),
            "urn:grapharch:project:local"
        );
    }
}
