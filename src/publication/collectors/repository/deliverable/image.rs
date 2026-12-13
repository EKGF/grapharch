//! Container image references as a publish step names them.
use {
    super::model::{RegistryHost, RepositoryPath},
    crate::publication::core::repository::forge::ForgeRepository,
    anyhow::{Result, ensure},
    url::Url,
};

/// An image without its tag or digest: `registry/namespace/name`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImageReference {
    pub(crate) host: RegistryHost,
    /// Repository path below the registry, such as `ekgf/grapharch`.
    pub(crate) path: String,
}

impl ImageReference {
    /// Parse `[host/]path[:tag][@digest]`; Docker Hub is the default
    /// registry and `library/` its default namespace.
    pub(crate) fn parse(value: &str) -> Result<Self> {
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        let value = value.split('@').next().unwrap_or_default();
        let value = match value.rsplit_once(':') {
            Some((name, tag)) if !tag.contains('/') => name,
            _ => value,
        };
        ensure!(
            !value.is_empty() && !value.contains("${{") && !value.contains('$'),
            "unresolved image reference {value:?}"
        );
        let (host, path) = match value.split_once('/') {
            Some((first, rest))
                if first.contains('.') ||
                    first.contains(':') ||
                    first == "localhost" =>
            {
                (first, rest.to_owned())
            },
            Some(_) => ("docker.io", value.to_owned()),
            None => ("docker.io", format!("library/{value}")),
        };
        let path = path.to_ascii_lowercase();
        ensure!(
            path.split('/').all(|part| {
                !part.is_empty() &&
                    part.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || b"._-".contains(&b)
                    })
            }),
            "invalid image repository {path:?}"
        );
        Ok(Self { host: RegistryHost::try_new(host)?, path })
    }

    pub(crate) fn name(&self) -> String {
        format!("{}/{}", self.host.as_str(), self.path)
    }

    /// The image's public page on registries with a known layout.
    pub(crate) fn page(&self, forge: Option<&ForgeRepository>) -> Option<Url> {
        let url = match self.host.as_str() {
            "docker.io" => {
                match self.path.strip_prefix("library/") {
                    Some(name) => format!("https://hub.docker.com/_/{name}"),
                    None => format!("https://hub.docker.com/r/{}", self.path),
                }
            },
            "quay.io" => format!("https://quay.io/repository/{}", self.path),
            "ghcr.io" => {
                let (owner, image) = self.path.split_once('/')?;
                match forge.filter(|forge| {
                    forge.host() == "github.com" &&
                        forge.namespace().eq_ignore_ascii_case(owner)
                }) {
                    Some(forge) => format!(
                        "https://github.com/{}/{}/pkgs/container/{image}",
                        forge.namespace(),
                        forge.name()
                    ),
                    None => format!(
                        "https://github.com/users/{owner}/packages/container/package/{image}"
                    ),
                }
            },
            _ => return None,
        };
        Url::parse(&url).ok()
    }
}

/// The Dockerfile a build reads: `file`, else `Dockerfile` in `context`.
pub(super) fn dockerfile(
    file: Option<&str>,
    context: Option<&str>,
) -> Option<RepositoryPath> {
    if let Some(file) = file {
        return RepositoryPath::try_new(file).ok();
    }
    let context = context.map(|c| c.trim()).filter(|c| {
        !c.is_empty() && *c != "." && !c.contains("${{") && !c.contains("://")
    });
    let context = context.and_then(|c| RepositoryPath::try_new(c).ok());
    RepositoryPath::join(context.as_ref(), "Dockerfile").ok()
}

#[cfg(test)]
mod tests {
    use super::ImageReference;

    #[test]
    fn image_references_drop_tags_and_default_to_docker_hub() {
        let image =
            ImageReference::parse("ghcr.io/EKGF/grapharch:1.2").unwrap();
        assert_eq!(image.name(), "ghcr.io/ekgf/grapharch");
        let image = ImageReference::parse("nginx:latest").unwrap();
        assert_eq!(image.name(), "docker.io/library/nginx");
        assert_eq!(
            image.page(None).unwrap().as_str(),
            "https://hub.docker.com/_/nginx"
        );
        let image =
            ImageReference::parse("localhost:5000/app@sha256:ab").unwrap();
        assert_eq!(image.name(), "localhost:5000/app");
        assert!(ImageReference::parse("${{ env.IMAGE }}:x").is_err());
    }
}
