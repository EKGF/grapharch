//! Which definitions files a zero-configuration build publishes: the one set
//! the repository declares, or the files a `.grapharch/` overlay names with
//! `ga:definitions`.
use {
    super::detect::{DefinitionFile, DefinitionFiles, FileContent},
    anyhow::{Result, bail, ensure},
    std::path::Path,
};

/// The definitions files a build publishes, in path order.
pub(in crate::app::quick_build) struct DefinitionSelection<'a> {
    // bounded: the definitions files of one repository.
    files:     Vec<&'a DefinitionFile>,
    /// Files that each declare a project, when nothing decides between them.
    // bounded: as above.
    competing: Vec<&'a DefinitionFile>,
}

impl<'a> DefinitionSelection<'a> {
    /// Select the files `named` by an overlay, else the one file declaring a
    /// project; several such files without a selection publish nothing.
    pub(in crate::app::quick_build) async fn choose(
        root: &Path,
        files: &'a DefinitionFiles,
        named: &[String],
    ) -> Result<Self> {
        if !named.is_empty() {
            let mut selected = Vec::new();
            for name in named {
                let Some(file) =
                    files.iter().find(|file| &file.relative == name)
                else {
                    let path = root.join(name);
                    if async_fs_io::try_exists(&path).await? &&
                        let FileContent::Unreadable(reason) =
                            FileContent::of(&path.into()).await?
                    {
                        bail!(
                            "ga:definitions names {name}, which cannot be \
                             read: {reason}"
                        )
                    }
                    bail!(
                        "ga:definitions names {name}, which is not a \
                         discovered RDF file declaring GraphArch publication \
                         definitions"
                    )
                };
                ensure!(
                    file.refines,
                    "ga:definitions names {name}, which declares no ga:Project"
                );
                // A project without an IRI has no targets. Its hints count,
                // and there is nothing to publish.
                if !file.projects.is_empty() {
                    selected.push(file);
                }
            }
            selected.sort_by(|a, b| a.relative.cmp(&b.relative));
            selected.dedup_by(|a, b| a.relative == b.relative);
            return Ok(Self { files: selected, competing: Vec::new() });
        }
        let declaring: Vec<&DefinitionFile> = files
            .iter()
            .filter(|file| !file.projects.is_empty() && !file.nested)
            .collect();
        if declaring.len() > 1 {
            return Ok(Self { files: Vec::new(), competing: declaring });
        }
        Ok(Self { files: declaring, competing: Vec::new() })
    }

    pub(in crate::app::quick_build) fn files(&self) -> &[&'a DefinitionFile] {
        &self.files
    }

    /// The names of the files between which nothing decides.
    pub(in crate::app::quick_build) fn competing(&self) -> Vec<String> {
        self.competing
            .iter()
            .map(|file| file.file.name().to_owned())
            .collect() // bounded: `self.competing`.
    }
}
