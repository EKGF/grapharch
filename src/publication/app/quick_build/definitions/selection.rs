//! Which definitions files a zero-configuration build publishes: the one set
//! the repository declares, or the files a `.grapharch/` overlay names with
//! `ga:definitions`.
use {
    super::detect::{DefinitionFile, DefinitionFiles},
    anyhow::{Result, ensure},
    std::fmt,
};

/// Several files declare a `ga:Project` and nothing selects one of them.
#[derive(Debug)]
pub struct CompetingDefinitions {
    /// The competing files, relative to the source root, in path order.
    pub files: Vec<String>,
}

impl fmt::Display for CompetingDefinitions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} publication definition files each declare a ga:Project:",
            self.files.len()
        )?;
        for file in &self.files {
            writeln!(f, "  {file}")?;
        }
        write!(
            f,
            "select the definitions to build in a `.grapharch/project.ttl` \
             overlay, for example `<urn:example:overlay> a ga:SiteOverlay ; \
             ga:definitions \"{}\" .`",
            self.files[0]
        )
    }
}

impl std::error::Error for CompetingDefinitions {}

/// The definitions files a build publishes, in path order.
pub(in crate::publication::app::quick_build) struct DefinitionSelection<'a>(
    // bounded: the definitions files of one repository.
    Vec<&'a DefinitionFile>,
);

impl<'a> DefinitionSelection<'a> {
    /// Select the files `named` by an overlay, else the one file declaring a
    /// project; several such files without a selection are an error.
    pub(in crate::publication::app::quick_build) fn choose(
        files: &'a DefinitionFiles,
        named: &[String],
    ) -> Result<Self> {
        if !named.is_empty() {
            let mut selected = Vec::new();
            for name in named {
                let file = files
                    .iter()
                    .find(|file| &file.relative == name)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "ga:definitions names {name}, which is not a \
                             discovered RDF file declaring GraphArch \
                             publication definitions"
                        )
                    })?;
                ensure!(
                    !file.projects.is_empty(),
                    "ga:definitions names {name}, which declares no ga:Project"
                );
                selected.push(file);
            }
            selected.sort_by(|a, b| a.relative.cmp(&b.relative));
            selected.dedup_by(|a, b| a.relative == b.relative);
            return Ok(Self(selected));
        }
        let declaring: Vec<&DefinitionFile> = files
            .iter()
            .filter(|file| !file.projects.is_empty())
            .collect();
        if declaring.len() > 1 {
            return Err(CompetingDefinitions {
                files: declaring
                    .iter()
                    .map(|file| file.relative.clone())
                    .collect(),
            }
            .into());
        }
        Ok(Self(declaring))
    }

    pub(in crate::publication::app::quick_build) fn files(
        &self,
    ) -> &[&'a DefinitionFile] {
        &self.0
    }
}
