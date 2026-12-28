//! The collectors of the source files that no package holds, and the one
//! issue that counts those without a page.
use {
    super::discovered::PythonCode,
    anyhow::Result,
    async_trait::async_trait,
    grapharch_collectors_repository::LooseRustFiles,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        page::source_path,
        source_walk::LooseCode,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The discovered files of a project among which source files can be loose.
pub struct LooseSources<'a> {
    pub project: &'a NamedNode,
    pub root:    &'a Path,
    // bounded: the discovery source budget.
    pub files:   &'a [PathBuf],
    /// Which Python files are code; each has its own collector.
    pub python:  &'a PythonCode,
    pub rule:    &'a LooseCode,
}

impl LooseSources<'_> {
    /// The collector of the Rust files, and that of the count.
    pub async fn collectors(&self) -> Result<Vec<Arc<dyn Collector>>> {
        let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: two.
        let rust = LooseRustFiles::among(
            self.project,
            self.root,
            self.files,
            self.rule,
        )
        .await?;
        let mut count = rust.left_out();
        for file in self.files {
            let relative = source_path(self.root, file)?;
            if self.python.leaves_out(Path::new(&relative)) {
                count += 1;
            }
        }
        if !rust.is_empty() {
            work.push(Arc::new(rust));
        }
        if count > 0 {
            work.push(Arc::new(LeftOutCode {
                project: self.project.clone(),
                processor: identity("loose-code-left-out", &[self
                    .project
                    .as_str()]),
                count,
            }));
        }
        Ok(work)
    }
}

/// Reports how many scripts and tests have no page.
struct LeftOutCode {
    project:   NamedNode,
    processor: NamedNode,
    count:     usize,
}

#[async_trait]
impl Collector for LeftOutCode {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
            describes: Described::Project,
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let (files, have) = if self.count == 1 {
            ("file", "has")
        } else {
            ("files", "have")
        };
        let issue = Diagnostic::new(
            Severity::Info,
            "loose-code-left-out",
            format!(
                "{} Python or Rust {files} in scripts/ or tests/ directories, \
                 or named test_*.py, {have} no page under Code",
                self.count
            ),
            self.project.as_str(),
        )
        .suggest(
            "To publish them, name them with ga:includeSourcePattern on the \
             ga:Project of the website, such as \"scripts/**\"",
        );
        Observer {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
        }
        .contribute(output, &self.project, issue)
        .await?;
        Ok(format!(
            "{}:{}",
            self.processor.as_str(),
            self.count
        ))
    }
}
