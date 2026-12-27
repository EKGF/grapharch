//! The quality issue of the references that lead to no block.
use {
    super::SiteNames,
    crate::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        writer::ContributionStream,
    },
    anyhow::Result,
    async_trait::async_trait,
    oxrdf::NamedNode,
};

/// Reports, once for a site, how many references are plain text.
pub struct UnresolvedNames {
    project:   NamedNode,
    processor: NamedNode,
    message:   String,
}

impl SiteNames {
    /// The collector that reports the references of `project` that lead to
    /// no block, if there are any.
    pub fn report(&self, project: &NamedNode) -> Option<UnresolvedNames> {
        let message = self.unresolved()?;
        let processor = identity("mdx-names", &[project.as_str(), &message]);
        Some(UnresolvedNames { project: project.clone(), processor, message })
    }
}

#[async_trait]
impl Collector for UnresolvedNames {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
            describes: Described::Project,
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        Observer {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
        }
        .contribute(
            output,
            &self.project,
            Diagnostic::new(
                Severity::Info,
                "mdx-reference-unresolved",
                &self.message,
                self.project.as_str(),
            ),
        )
        .await?;
        Ok(self.processor.as_str().to_owned())
    }
}
