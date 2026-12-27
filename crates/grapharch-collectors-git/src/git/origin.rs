//! What a publication calls the repository its sources come from: the public
//! URL of its remote, or for a remote on the machine that builds the
//! publication, and for a clone without a remote, only its name.
use {
    super::{identity, public_repository_url},
    anyhow::{Context, Result},
    grapharch_core::{
        file_identity::{FileIri, FileScope},
        repository::{forge::ForgeRepository, project::ProjectIri},
    },
    oxrdf::NamedNode,
    std::{
        fmt,
        path::{Path, PathBuf},
    },
};

/// The scheme that names a file at one commit of a repository without a
/// public URL.
const LOCAL_SCHEME: &str = "grapharch-repository";

/// The public identity of one repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepositoryOrigin {
    /// Its credential-free URL.
    Public(url::Url),
    /// The name of a repository that has no public URL.
    Local(String),
}

impl RepositoryOrigin {
    /// The identity of the repository at `location`, a Git URL or a local
    /// path. A repository on a known forge has one identity, however its
    /// remote is written.
    pub fn of(location: &str) -> Result<Self> {
        let url = public_repository_url(location)?;
        if url.scheme() != "file" {
            return Ok(Self::Public(on_forge(&url).unwrap_or(url)));
        }
        let path = url
            .to_file_path()
            .map_err(|()| anyhow::anyhow!("invalid file repository URL"))?;
        Self::named(&path)
    }

    /// The identity of the repository checked out at `root`: its `origin`
    /// remote, else its directory.
    pub(crate) fn of_checkout(
        repository: &gix::Repository,
        root: &Path,
    ) -> Result<Self> {
        let Some(remote) = repository.try_find_remote("origin") else {
            return Self::named(root);
        };
        let remote = remote?;
        let url = remote
            .url(gix::remote::Direction::Fetch)
            .context("origin remote has no fetch URL")?;
        let configured = url.to_string();
        if url.scheme == gix::url::Scheme::File &&
            !configured.starts_with("file:")
        {
            // A relative remote names its repository from the checkout.
            let path =
                lexically_normal(&root.join(std::str::from_utf8(&url.path)?));
            return Self::named(&path);
        }
        Self::of(&configured)
    }

    /// The identity of what a build reads from `directory`: the repository
    /// that holds it, else the directory itself.
    pub async fn enclosing(directory: &Path) -> Result<Self> {
        let directory = async_fs_io::canonicalize(directory).await?;
        tokio::task::spawn_blocking(move || {
            for root in directory.ancestors() {
                if root.join(".git").symlink_metadata().is_ok() {
                    let repository =
                        gix::open(root).context("open local Git clone")?;
                    return Self::of_checkout(&repository, root);
                }
            }
            Self::named(&directory)
        })
        .await?
    }

    /// The name of the repository at `path`, without the suffix and the
    /// directory that Git itself adds.
    fn named(path: &Path) -> Result<Self> {
        let directory = if path.file_name().is_some_and(|name| name == ".git") {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.strip_suffix(".git").unwrap_or(name))
            .unwrap_or("repository");
        Ok(Self::Local(name.to_owned()))
    }

    /// The URL or the name.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Public(url) => url.as_str(),
            Self::Local(name) => name,
        }
    }

    /// The project of a repository with a public URL.
    pub fn project(&self) -> Option<ProjectIri> {
        self.url().map(ProjectIri::of_remote)
    }

    /// What versions before 0.3.38 called this repository, which kept the
    /// spelling of the remote.
    // bounded: three schemes, with and without `.git`.
    pub fn earlier(&self) -> Vec<Self> {
        let mut earlier = vec![self.clone()];
        if let Self::Public(url) = self &&
            on_forge(url).as_ref() == Some(url)
        {
            let address = url.as_str().trim_start_matches("https://");
            for scheme in ["https", "ssh", "git"] {
                for end in ["", ".git"] {
                    earlier.extend(
                        url::Url::parse(&format!("{scheme}://{address}{end}"))
                            .map(Self::Public),
                    );
                }
            }
        }
        earlier
    }

    /// The identity of `directory` itself, whatever its remote.
    pub fn of_directory(directory: &Path) -> Result<Self> {
        Self::named(directory)
    }

    /// The URL, when the repository has a public one.
    pub(crate) fn url(&self) -> Option<&url::Url> {
        match self {
            Self::Public(url) => Some(url),
            Self::Local(_) => None,
        }
    }

    /// What the paths in this repository are unique in, for the files that
    /// `project` takes from it.
    pub fn scope(&self, project: &NamedNode) -> FileScope {
        match self {
            Self::Public(url) => FileScope::Repository(url.clone()),
            Self::Local(name) => FileScope::without_address(project, name),
        }
    }

    /// The identifier of the file at the repository-relative path
    /// `relative`, at any commit, when no declared project is known.
    pub fn file(&self, relative: &str) -> FileIri {
        match self {
            Self::Public(url) => FileScope::Repository(url.clone()),
            Self::Local(name) => FileScope::Directory(name.clone()),
        }
        .file(relative)
    }

    /// What marks an output as made from the sources at `relative`. Outputs
    /// that exist already have this mark, so it is not the identifier of a
    /// file.
    pub fn output_mark(&self, relative: &str) -> NamedNode {
        identity("git-file", &[self.as_str(), relative])
    }

    /// Where the file at `path` is found at `commit`.
    pub(super) fn blob_url(&self, commit: &str, path: &str) -> Result<String> {
        let mut base = match self {
            Self::Public(url) if url.host_str() == Some("github.com") => {
                let mut raw =
                    url::Url::parse("https://raw.githubusercontent.com")?;
                raw.set_path(url.path());
                raw
            },
            Self::Public(url) => url.clone(),
            Self::Local(name) => {
                let mut local = url::Url::parse(&format!("{LOCAL_SCHEME}:/"))?;
                local
                    .path_segments_mut()
                    .map_err(|()| anyhow::anyhow!("no hierarchical path"))?
                    .push(name);
                local
            },
        };
        let root = base
            .path()
            .trim_end_matches('/')
            .trim_end_matches(".git")
            .to_owned();
        base.set_path(&root);
        base.path_segments_mut()
            .map_err(|()| {
                anyhow::anyhow!("repository must have a hierarchical URL")
            })?
            .push(commit)
            .extend(path.split('/'));
        Ok(base.into())
    }
}

impl fmt::Display for RepositoryOrigin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The web address of the repository at `remote`, when its forge is known.
/// An address with a port of its own is kept: it is not the forge's usual
/// one.
fn on_forge(remote: &url::Url) -> Option<url::Url> {
    if !matches!(remote.scheme(), "ssh" | "git") &&
        (remote.scheme() != "https" || remote.port().is_some())
    {
        return None;
    }
    let repository = ForgeRepository::from_remote(remote.as_str());
    repository
        .ok()
        .flatten()
        .map(|repository| repository.web_url())
}

/// `path` with `.` and `..` resolved by its components alone, without
/// reading the filesystem: a relative origin names its repository from the
/// checkout, not through it.
fn lexically_normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {},
            std::path::Component::ParentDir => {
                if !normal.pop() {
                    normal.push(component);
                }
            },
            other => normal.push(other),
        }
    }
    normal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_on_this_machine_has_only_a_name() -> Result<()> {
        let directory = std::env::temp_dir();
        for (path, name) in [
            ("harbour.git", "harbour"),
            ("a harbour", "a harbour"),
            ("harbour/.git", "harbour"),
        ] {
            let path = directory.join(path);
            let url = url::Url::from_directory_path(&path).unwrap();
            for location in [path.to_str().unwrap(), url.as_str()] {
                let origin = RepositoryOrigin::of(location)?;
                assert_eq!(origin, RepositoryOrigin::Local(name.into()));
                assert_eq!(origin.url(), None);
            }
        }
        assert_eq!(
            RepositoryOrigin::Local("a harbour".into())
                .blob_url("abc123", "ontology/a b.ttl")?,
            "grapharch-repository:/a%20harbour/abc123/ontology/a%20b.ttl"
        );
        Ok(())
    }

    #[test]
    fn blob_urls_support_scp_syntax_without_exposing_credentials() -> Result<()>
    {
        assert_eq!(
            RepositoryOrigin::of("git@github.com:EKGF/ekg-ontologies.git")?
                .blob_url("abc123", "folder/a b.ttl")?,
            "https://raw.githubusercontent.com/EKGF/ekg-ontologies/abc123/folder/a%20b.ttl"
        );
        let url = RepositoryOrigin::of(
            "https://secret:token@github.com/EKGF/ekg-ontologies.git",
        )?
        .blob_url("abc123", "ontology.ttl")?;
        assert!(!url.contains("secret") && !url.contains("token"));
        Ok(())
    }

    #[test]
    fn a_repository_on_a_forge_has_one_identity_for_every_remote_spelling()
    -> Result<()> {
        for location in [
            "https://github.com/EKGF/ekg-ontologies",
            "https://github.com/EKGF/ekg-ontologies.git",
            "https://user:SECRET@github.com/EKGF/ekg-ontologies.git",
            "git@github.com:EKGF/ekg-ontologies.git",
            "ssh://git@github.com:22/EKGF/ekg-ontologies",
        ] {
            assert_eq!(
                RepositoryOrigin::of(location)?.as_str(),
                "https://github.com/EKGF/ekg-ontologies",
                "{location}"
            );
        }
        // Without knowing the host, its other addresses are not known.
        for (location, url) in [
            (
                "https://git.example.org/o/r.git",
                "https://git.example.org/o/r.git",
            ),
            (
                "https://gitlab.example.org:8443/o/r.git",
                "https://gitlab.example.org:8443/o/r.git",
            ),
        ] {
            assert_eq!(RepositoryOrigin::of(location)?.as_str(), url);
        }
        Ok(())
    }

    #[test]
    fn neither_the_origin_nor_the_project_holds_a_token() -> Result<()> {
        for location in [
            "https://SECRET@git.example.org/o/r.git",
            "https://user:SECRET@git.example.org/o/r.git",
            "https://git.example.org/o/r.git?private_token=SECRET",
            "https://git.example.org/o/r.git#SECRET",
        ] {
            let origin = RepositoryOrigin::of(location)?;
            assert_eq!(
                origin.as_str(),
                "https://git.example.org/o/r.git",
                "{location}"
            );
            assert_eq!(
                origin.project().unwrap().as_str(),
                "urn:grapharch:project:o/r"
            );
        }
        assert_eq!(
            RepositoryOrigin::Local("r".into()).project(),
            None
        );
        Ok(())
    }
}
