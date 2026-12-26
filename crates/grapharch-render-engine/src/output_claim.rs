//! Which earlier output a build may replace at its destination.
use {
    super::{files::Ticket, model::PublicationManifest},
    anyhow::{Result, bail},
    grapharch_core::repository::project::ProjectIri,
    serde::{Deserialize, Serialize},
    std::path::{Path, PathBuf},
};

/// The target whose files an output directory holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputOwner {
    pub project: String,
    pub target:  String,
}

impl OutputOwner {
    pub(crate) fn of(manifest: &PublicationManifest) -> Self {
        Self {
            project: manifest.project.clone(),
            target:  manifest.target.clone(),
        }
    }

    /// Every repository without a remote has the same project, so its name
    /// does not tell one from another.
    fn is_local(&self) -> bool { self.project == ProjectIri::local().as_str() }
}

/// What a build may replace. The default is only the output of its own
/// target. Files that no build wrote are never replaced.
#[derive(Clone, Debug, Default)]
pub struct OutputClaim {
    /// The directory is GraphArch's own: any output in it may be replaced.
    whole:   bool,
    /// What the same sources were called by earlier versions.
    // bounded: the known spellings of one remote.
    earlier: Vec<OutputOwner>,
    /// The identity of the source directory.
    source:  Option<String>,
    /// The documentation graph beside the earlier output.
    graph:   Option<PathBuf>,
}

impl OutputClaim {
    /// The outputs of the source directory `source`, also when an earlier
    /// version named it as one of `earlier`.
    pub fn of_source(source: String, earlier: Vec<OutputOwner>) -> Self {
        Self {
            whole: false,
            earlier,
            source: Some(source),
            graph: None,
        }
    }

    /// Also the output of any other project.
    pub fn whole(self) -> Self { Self { whole: true, ..self } }

    /// `graph` is the documentation graph of the earlier output.
    pub fn recorded_in(self, graph: PathBuf) -> Self {
        Self { graph: Some(graph), ..self }
    }

    pub(crate) fn graph(&self) -> Option<&Path> { self.graph.as_deref() }

    pub(crate) fn source(&self) -> Option<&str> { self.source.as_deref() }

    /// Fail unless `own` may replace the output of `owner` at `destination`,
    /// which was built from `source` when that is known.
    pub(crate) fn admit(
        &self,
        own: &OutputOwner,
        owner: &OutputOwner,
        source: Option<&str>,
        destination: &Path,
        request: &Path,
    ) -> Result<()> {
        if self.accepts(own, owner, source) {
            return Ok(());
        }
        let remedy = format!(
            "build into another directory with --output, or remove it \
             together with {}",
            request.display()
        );
        if own == owner {
            bail!(
                "{} holds the output of another directory without a Git \
                 remote; {remedy}",
                destination.display()
            )
        }
        bail!(
            "{} holds the output of target {} of project {}, not of target {} \
             of project {}; {remedy}",
            destination.display(),
            owner.target,
            owner.project,
            own.target,
            own.project,
        )
    }

    pub(crate) fn accepts(
        &self,
        own: &OutputOwner,
        owner: &OutputOwner,
        source: Option<&str>,
    ) -> bool {
        if self.whole || self.earlier.contains(owner) {
            return true;
        }
        match self.source() {
            // A remote that was added or removed changes the project, but
            // not the directory.
            Some(claimed) if own.is_local() || owner.is_local() => {
                source == Some(claimed)
            },
            _ => own == owner,
        }
    }
}

impl Ticket {
    /// The target that asked for the output.
    pub(crate) fn owner(&self) -> OutputOwner {
        OutputOwner {
            project: self.project.clone(),
            target:  self.target.clone(),
        }
    }

    /// Whether the files of `owner` are this request's, or the ones it was
    /// admitted to replace.
    pub(crate) fn holds(&self, owner: &OutputOwner) -> bool {
        self.replaces.as_ref() == Some(owner) || self.owner() == *owner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(project: &str) -> OutputOwner {
        OutputOwner {
            project: project.into(),
            target:  format!("{project}:site"),
        }
    }

    #[test]
    fn an_output_is_replaced_by_its_own_sources_only() {
        let new = owner("urn:grapharch:project:o/r");
        let old = owner("urn:grapharch:quick-project:1");
        let local = owner(ProjectIri::local().as_str());
        let other = owner("urn:grapharch:project:o/other");
        let claim = OutputClaim::of_source("here".into(), vec![old.clone()]);
        assert!(claim.accepts(&new, &new, None));
        assert!(claim.accepts(&new, &old, None));
        assert!(!claim.accepts(&new, &other, Some("here")));
        // A remote was added, or removed.
        assert!(claim.accepts(&new, &local, Some("here")));
        assert!(claim.accepts(&local, &new, Some("here")));
        // Two directories without a remote have the same name.
        assert!(claim.accepts(&local, &local, Some("here")));
        assert!(!claim.accepts(&local, &local, Some("there")));
        assert!(!claim.accepts(&local, &local, None));
        assert!(claim.whole().accepts(&new, &other, None));
        assert!(!OutputClaim::default().accepts(&new, &old, None));
    }
}
