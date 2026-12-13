//! The `_dark` rendition `build_plantuml` writes when `theme_enabled` is set:
//! the same source with its light theme include replaced by the dark one.
use {
    super::source::Substitution,
    crate::publication::core::{dataset::identity, view::RevisionView},
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::path::{Component, Path},
};

pub(super) struct DarkRendition {
    /// Content-relative SVG route of the dark rendition.
    pub output:       String,
    pub asset:        NamedNode,
    pub substitution: Substitution,
}

impl DarkRendition {
    /// Read the optional dark-variant declaration of one collector use. The
    /// three properties are given together or not at all.
    pub(super) async fn configured(
        project: &str,
        processor: &NamedNode,
        root: &Path,
        content: &Path,
        view: &RevisionView,
    ) -> Result<Option<Self>> {
        let text = async |name| -> Result<Option<String>> {
            match view.optional(processor, name).await? {
                Some(Term::Literal(value)) => Ok(Some(value.value().into())),
                None => Ok(None),
                _ => anyhow::bail!("ga:{name} must be a path literal"),
            }
        };
        let destination = text("darkDestination").await?;
        let light = text("lightThemeInclude").await?;
        let dark = text("darkThemeInclude").await?;
        let (destination, light, dark) = match (destination, light, dark) {
            (None, None, None) => return Ok(None),
            (Some(destination), Some(light), Some(dark)) => {
                (destination, light, dark)
            },
            _ => {
                anyhow::bail!(
                    "ga:darkDestination, ga:lightThemeInclude and \
                     ga:darkThemeInclude are declared together"
                )
            },
        };
        let include = async |value: &str| -> Result<std::path::PathBuf> {
            let path = Path::new(value);
            ensure!(
                path.components().all(|p| matches!(p, Component::Normal(_))) &&
                    path.extension().is_some_and(|ext| ext == "puml"),
                "PlantUML theme include must be a project-relative .puml file"
            );
            let path = async_fs_io::canonicalize(root.join(path)).await?;
            ensure!(
                path.starts_with(root),
                "PlantUML theme include escapes project root"
            );
            Ok(path)
        };
        let substitution = Substitution {
            from: include(&light).await?,
            to:   include(&dark).await?,
        };
        let output = super::output_path(root, content, &destination)?;
        Ok(Some(Self {
            asset: identity("local-image-asset", &[project, &output]),
            output,
            substitution,
        }))
    }
}
