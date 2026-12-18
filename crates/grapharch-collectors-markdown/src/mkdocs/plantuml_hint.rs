//! The `build_plantuml` plugin's directory layout, read as data and wired to
//! one `ga:PlantUmlFileCollector` use per diagram source. Diagrams render
//! locally with the pinned PlantUML runtime; no server is contacted.
use {
    anyhow::{Result, ensure},
    grapharch_core::yaml::Value,
    std::path::{Component, Path, PathBuf},
};

/// Project-relative diagram directories declared by `build_plantuml`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PlantUmlHint {
    root:   PathBuf,
    input:  PathBuf,
    output: PathBuf,
    theme:  Option<ThemeHint>,
}

/// `theme_enabled`: each diagram is also rendered to `<name>_dark.svg` with
/// its light theme include replaced by the dark one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ThemeHint {
    /// Project-relative light theme include.
    pub(super) light: PathBuf,
    /// Project-relative dark theme include.
    pub(super) dark:  PathBuf,
}
impl PlantUmlHint {
    pub(super) fn read(options: Option<&Value>) -> Result<Self> {
        let text = |key: &str, default: &str| -> Result<PathBuf> {
            let value = options
                .and_then(|o| o.get(key))
                .map(|v| {
                    v.as_str().ok_or_else(|| {
                        anyhow::anyhow!("build_plantuml.{key} must be text")
                    })
                })
                .transpose()?
                .unwrap_or(default);
            let path = PathBuf::from(value);
            ensure!(
                !value.is_empty() &&
                    path.components()
                        .all(|c| matches!(c, Component::Normal(_))),
                "build_plantuml.{key} must be relative without traversal"
            );
            Ok(path)
        };
        let root = text("diagram_root", "docs/diagrams")?;
        let enabled = match options.and_then(|o| o.get("theme_enabled")) {
            None => false,
            Some(value) => {
                value.as_bool().ok_or_else(|| {
                    anyhow::anyhow!(
                        "build_plantuml.theme_enabled must be a boolean"
                    )
                })?
            },
        };
        let theme = if enabled {
            let folder = root.join(text("theme_folder", "include/themes")?);
            Some(ThemeHint {
                light: folder.join(text("theme_light", "light.puml")?),
                dark:  folder.join(text("theme_dark", "dark.puml")?),
            })
        } else {
            None
        };
        Ok(Self {
            input: text("input_folder", "src")?,
            output: text("output_folder", "out")?,
            root,
            theme,
        })
    }

    /// The theme variant settings, when `theme_enabled` is set.
    pub(super) const fn theme(&self) -> Option<&ThemeHint> {
        self.theme.as_ref()
    }

    /// The `_dark` SVG `build_plantuml` writes next to `output`.
    pub(super) fn dark_destination(output: &Path) -> Option<PathBuf> {
        let stem = output.file_stem()?.to_str()?;
        Some(output.with_file_name(format!("{stem}_dark.svg")))
    }

    /// The project-relative source directory.
    pub(super) fn sources(&self) -> PathBuf { self.root.join(&self.input) }

    /// The project-relative SVG that `build_plantuml` writes for `source`.
    pub(super) fn destination(&self, source: &Path) -> Option<PathBuf> {
        let relative = source.strip_prefix(self.sources()).ok()?;
        Some(
            self.root
                .join(&self.output)
                .join(relative)
                .with_extension("svg"),
        )
    }
}

impl PlantUmlHint {
    /// The project-relative `.puml` sources, sorted, at most `limit`.
    pub(super) async fn files(
        &self,
        project: &Path,
        limit: usize,
    ) -> Result<Vec<PathBuf>> {
        // bounded: at most `limit` diagram sources.
        let mut found = Vec::new();
        let mut pending = vec![(self.sources(), 0_usize)];
        while let Some((directory, depth)) = pending.pop() {
            let mut entries = match async_fs_io::DirectoryReader::open(
                project.join(&directory),
            )
            .await
            {
                Ok(entries) => entries,
                // A configured but absent directory has no diagrams.
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) =>
                {
                    continue
                },
                Err(error) => return Err(error.into()),
            };
            while let Some(entry) = entries.next().await? {
                let kind = entry.kind();
                let path = directory.join(entry.name());
                if matches!(kind, async_fs_io::DirectoryEntryKind::Directory) &&
                    depth < 4
                {
                    pending.push((path, depth + 1));
                } else if matches!(kind, async_fs_io::DirectoryEntryKind::File) &&
                    path.extension().is_some_and(|e| e == "puml")
                {
                    found.push(path);
                    ensure!(
                        found.len() <= limit,
                        "build_plantuml sources exceed {limit} diagrams"
                    );
                }
            }
        }
        found.sort();
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_mirrors_the_plugin_layout() {
        let hint = PlantUmlHint::read(Some(
            &grapharch_core::yaml::from_str(
                "diagram_root: docs/diagrams\ninput_folder: \
                 src\noutput_folder: out\n",
            )
            .unwrap(),
        ))
        .unwrap();
        assert_eq!(
            hint.destination(Path::new("docs/diagrams/src/a/b.puml")),
            Some(PathBuf::from("docs/diagrams/out/a/b.svg"))
        );
        assert!(
            PlantUmlHint::read(Some(
                &grapharch_core::yaml::from_str("diagram_root: ../x\n")
                    .unwrap()
            ))
            .is_err()
        );
        assert!(hint.theme().is_none());
        let themed = PlantUmlHint::read(Some(
            &grapharch_core::yaml::from_str(
                "theme_enabled: true\ntheme_folder: \
                 include/themes\ntheme_light: light.puml\ntheme_dark: \
                 dark.puml\n",
            )
            .unwrap(),
        ))
        .unwrap();
        let theme = themed.theme().unwrap();
        assert_eq!(
            theme.dark,
            PathBuf::from("docs/diagrams/include/themes/dark.puml")
        );
        assert_eq!(
            PlantUmlHint::dark_destination(Path::new(
                "docs/diagrams/out/b.svg"
            )),
            Some(PathBuf::from("docs/diagrams/out/b_dark.svg"))
        );
    }
}
