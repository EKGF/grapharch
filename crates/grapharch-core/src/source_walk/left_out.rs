//! The sources a discovery found but had no room for, and the quality issue
//! that says so.
use {
    super::budget::{SETTING, SourceBudget},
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
    std::{collections::BTreeMap, fmt},
};

/// Most top-level directories that are counted by name.
const COUNTED: usize = 256;
/// Most of them that the issue names.
const NAMED: usize = 5;

/// How many sources were left out, and where they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOutSources {
    budget:      SourceBudget,
    count:       usize,
    /// The first of them in path order.
    first:       String,
    // bounded: COUNTED.
    directories: BTreeMap<String, usize>,
}

impl LeftOutSources {
    pub(super) fn new(budget: SourceBudget) -> Self {
        Self {
            budget,
            count: 0,
            first: String::new(),
            directories: BTreeMap::new(),
        }
    }

    /// Count the file at `relative`.
    pub(super) fn add(&mut self, relative: &str) {
        self.count += 1;
        if self.first.is_empty() || relative < self.first.as_str() {
            relative.clone_into(&mut self.first);
        }
        let Some((directory, _)) = relative.split_once('/') else {
            return;
        };
        if let Some(count) = self.directories.get_mut(directory) {
            *count += 1;
        } else if self.directories.len() < COUNTED {
            self.directories.insert(directory.to_owned(), 1);
        }
    }

    pub fn count(&self) -> usize { self.count }

    /// The collector that reports them as one quality issue of `project`.
    pub fn report(self, project: &NamedNode) -> LeftOutReport {
        let processor = identity("source-discovery", &[
            project.as_str(),
            &self.to_string(),
        ]);
        LeftOutReport { project: project.clone(), processor, sources: self }
    }
}

impl fmt::Display for LeftOutSources {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut largest: Vec<_> = self.directories.iter().collect(); // bounded: COUNTED.
        largest.sort_by_key(|(name, count)| {
            (std::cmp::Reverse(**count), name.as_str())
        });
        write!(
            formatter,
            "source discovery selects at most {} files; {} more are left out, \
             the first of them {}",
            self.budget.sources(),
            self.count,
            self.first
        )?;
        for (index, (name, count)) in largest.iter().take(NAMED).enumerate() {
            let lead = if index == 0 { ". Most are in " } else { ", " };
            write!(formatter, "{lead}{name}/ ({count})")?;
        }
        Ok(())
    }
}

/// Reports the sources a discovery left out.
pub struct LeftOutReport {
    project:   NamedNode,
    processor: NamedNode,
    sources:   LeftOutSources,
}

#[async_trait]
impl Collector for LeftOutReport {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
            describes: Described::Project,
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let issue = Diagnostic::new(
            Severity::Error,
            "too-many-source-files",
            self.sources.to_string(),
            self.project.as_str(),
        )
        .suggest(format!(
            "Exclude directories the website does not need with a \
             .grapharchignore file or ga:excludeSourcePattern, or raise \
             --max-sources (ga:{SETTING} on a project)"
        ));
        Observer {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
        }
        .contribute(output, &self.project, issue)
        .await?;
        Ok(self.processor.as_str().to_owned())
    }
}
