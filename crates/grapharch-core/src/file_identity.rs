//! The one identifier of a file. Everything a build learns about a file,
//! whichever collector finds it, is a statement about this resource.
//!
//! It is made of what tells the repository of the file from every other one,
//! and of the path of the file in that repository. It never depends on where
//! the repository is checked out, on a commit or on the content: a version of
//! a file is another resource, and a renamed file is another file.
use {
    crate::{dataset::identity, repository::project::ProjectIri},
    anyhow::Result,
    async_trait::async_trait,
    oxrdf::{NamedNode, Term},
    std::{fmt, path::Path},
    url::Url,
};

pub mod testing;

/// The identifier of one file, at any version of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileIri(NamedNode);

impl FileIri {
    pub fn as_str(&self) -> &str { self.0.as_str() }

    pub fn into_string(self) -> String { self.0.into_string() }
}

impl fmt::Display for FileIri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl From<FileIri> for NamedNode {
    fn from(file: FileIri) -> Self { file.0 }
}

impl From<FileIri> for Term {
    fn from(file: FileIri) -> Self { file.0.into() }
}

/// What the path of a file is unique in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileScope {
    /// A repository with a public address, which has no credentials and is
    /// spelled in one way.
    Repository(Url),
    /// The sources of a declared project, without a public address.
    Project(NamedNode),
    /// Another source of a declared project, without a public address of its
    /// own, by what the project calls it.
    Source { project: NamedNode, source: String },
    /// A directory, by its name alone: no address and no declared project
    /// tells it from another directory with the same name.
    Directory(String),
}

impl FileScope {
    /// The scope of the sources of `project`, which have no public address:
    /// the project, unless GraphArch itself made up its name, else the name
    /// of their directory.
    pub fn without_address(project: &NamedNode, directory: &str) -> Self {
        if ProjectIri::is_inferred(project) {
            Self::Directory(directory.to_owned())
        } else {
            Self::Project(project.clone())
        }
    }

    /// The scope of the sources that `project` calls `source`, which have no
    /// public address either.
    pub fn of_source(
        project: &NamedNode,
        source: &str,
        directory: &str,
    ) -> Self {
        match Self::without_address(project, directory) {
            Self::Project(project) => {
                Self::Source { project, source: source.to_owned() }
            },
            scope => scope,
        }
    }

    /// The file at `path`, which starts at the root of the repository, or of
    /// the directory, and is spelled as Git spells it.
    pub fn file(&self, path: &str) -> FileIri {
        // The first part keeps an address, a project and a name apart.
        FileIri(match self {
            Self::Repository(url) => {
                identity("file", &["repository", url.as_str(), path])
            },
            Self::Project(project) => {
                identity("file", &["project", project.as_str(), path])
            },
            Self::Source { project, source } => {
                identity("file", &[
                    "source",
                    project.as_str(),
                    source,
                    path,
                ])
            },
            Self::Directory(name) => {
                identity("file", &["directory", name, path])
            },
        })
    }
}

/// The repository of the files that are part of the program.
const GRAPHARCH: &str = "https://github.com/EKGF/grapharch";

/// A file on this machine, as the graph names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentifiedFile {
    pub iri:  FileIri,
    /// The path that starts at the root of the repository.
    pub path: String,
}

impl IdentifiedFile {
    /// The file at `path` in the GraphArch repository, which is part of the
    /// program. It is the same file in a checkout of that repository.
    pub(crate) fn built_in(path: &str) -> Result<Self> {
        Ok(Self {
            iri:  FileScope::Repository(Url::parse(GRAPHARCH)?).file(path),
            path: path.to_owned(),
        })
    }
}

/// Knows which repository holds a file, so that no collector needs to.
#[async_trait]
pub trait FileIdentifier: Send + Sync {
    /// The existing file at `file`, in the innermost repository that holds
    /// it.
    async fn identify(&self, file: &Path) -> Result<IdentifiedFile>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> NamedNode {
        NamedNode::new_unchecked("https://example.org/harbour")
    }

    #[test]
    fn every_part_of_a_scope_tells_files_apart() -> Result<()> {
        let scopes = [
            FileScope::Repository(Url::parse("https://example.org/harbour")?),
            FileScope::Project(declared()),
            FileScope::of_source(&declared(), "../quay", "quay"),
            FileScope::of_source(&declared(), "../berth", "quay"),
            FileScope::Directory("https://example.org/harbour".into()),
            FileScope::Directory("harbour".into()),
        ];
        let files: std::collections::BTreeSet<_> = scopes
            .iter()
            .flat_map(|scope| ["a.ttl", "A.ttl"].map(|path| scope.file(path)))
            .collect();
        assert_eq!(files.len(), 2 * scopes.len());
        assert_eq!(
            scopes[0].file("a.ttl"),
            scopes[0].clone().file("a.ttl")
        );
        Ok(())
    }

    #[test]
    fn only_a_declared_project_names_files_without_an_address() {
        assert_eq!(
            FileScope::without_address(&declared(), "harbour"),
            FileScope::Project(declared())
        );
        for inferred in [
            ProjectIri::local().into(),
            identity("mkdocs-project", &["x"]),
            identity("mdbook-project", &["x"]),
        ] {
            let directory = FileScope::Directory("harbour".into());
            assert_eq!(
                FileScope::without_address(&inferred, "harbour"),
                directory
            );
            assert_eq!(
                FileScope::of_source(&inferred, "../harbour", "harbour"),
                directory
            );
        }
    }
}
