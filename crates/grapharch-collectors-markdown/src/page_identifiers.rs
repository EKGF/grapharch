//! The identifiers that the pages of a website state with `subject`,
//! `fragment` and `fragments`. When several pages state the same one, one of
//! them has it. The others are published all the same, each with an
//! identifier that GraphArch makes, and an issue names the files.
use {
    super::page_head::{PageHead, StatedIdentifier},
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        page::{PageFormat, PageRank, route, source_path},
        source_file::SourceRoot,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    },
};

const CODE: &str = "page-identifier-shared";

/// A place in a file where an identifier is stated.
#[derive(Clone, Debug)]
struct Place {
    file: String,
    line: Option<u32>,
}

impl Place {
    fn location(&self) -> SourceLocation {
        match self.line {
            Some(line) => SourceLocation::line(&self.file, line),
            None => SourceLocation::file(&self.file),
        }
    }

    fn describe(&self) -> String {
        match self.line {
            Some(line) => format!("{} (line {line})", self.file),
            None => self.file.clone(),
        }
    }
}

/// An identifier that a page states and another one has.
struct Shared {
    identifier: NamedNode,
    first:      Place,
    second:     Place,
}

/// Which page of a website has each stated identifier.
#[derive(Default)]
pub struct PageIdentifiers {
    /// The identifiers that a page states and another one has, by its path.
    // bounded: the discovery source budget.
    elsewhere: BTreeMap<String, BTreeSet<NamedNode>>,
    // bounded: as above.
    shared:    Vec<Shared>,
}

impl PageIdentifiers {
    /// Read the pages among `files`, which are beneath `root`. The page that
    /// would have an address first has an identifier first too.
    pub async fn read(
        root: &Path,
        names: &SourceRoot,
        files: &[PathBuf],
    ) -> Result<Self> {
        let mut pages = Vec::new(); // bounded: the discovery source budget.
        for path in files {
            let Some(format) = PageFormat::of(path) else {
                continue
            };
            let head = PageHead::read(path).await?;
            if head.identifiers().is_empty() {
                continue;
            }
            let relative = source_path(root, path)?;
            // A permalink that is no address is the collector's to report.
            let address = route(&relative, head.permalink())
                .or_else(|_| route(&relative, None))
                .unwrap_or_default();
            pages.push((
                PageRank::new(relative, format, &address),
                names.file(path).name().to_owned(),
                head,
            ));
        }
        pages.sort_by(|(one, ..), (other, ..)| one.cmp(other));
        let mut identifiers = Self::default();
        // bounded: the identifiers of the pages above.
        let mut first = BTreeMap::<NamedNode, (usize, Place)>::new();
        for (index, (rank, file, head)) in pages.iter().enumerate() {
            for StatedIdentifier { iri, line } in head.identifiers() {
                let place = Place { file: file.clone(), line: *line };
                let (holder, kept) = first
                    .entry(iri.clone())
                    .or_insert_with(|| (index, place.clone()));
                if *holder != index &&
                    identifiers
                        .elsewhere
                        .entry(rank.path().to_owned())
                        .or_default()
                        .insert(iri.clone())
                {
                    identifiers.shared.push(Shared {
                        identifier: iri.clone(),
                        first:      kept.clone(),
                        second:     place,
                    });
                }
            }
        }
        Ok(identifiers)
    }

    /// The identifiers that the page at `path`, relative to the root, states
    /// and does not have.
    pub(crate) fn elsewhere(&self, path: &str) -> BTreeSet<NamedNode> {
        self.elsewhere.get(path).cloned().unwrap_or_default()
    }

    /// The collector of an issue for each page that does not have an
    /// identifier it states, if there is one.
    pub fn report(self, project: &NamedNode) -> Option<SharedIdentifiers> {
        (!self.shared.is_empty()).then(|| {
            SharedIdentifiers {
                processor: identity("page-identifiers", &[project.as_str()]),
                project:   project.clone(),
                shared:    self.shared,
            }
        })
    }
}

/// Reports the pages that state an identifier of another page.
pub struct SharedIdentifiers {
    project:   NamedNode,
    processor: NamedNode,
    // bounded: the discovery source budget.
    shared:    Vec<Shared>,
}

impl Shared {
    fn issue(&self) -> Diagnostic {
        let Self { identifier, first, second } = self;
        Diagnostic::new(
            Severity::Warning,
            CODE,
            format!(
                "{} and {} state the same identifier, {}. Both are published \
                 with their own title and address. Links to the identifier \
                 lead to {}",
                first.describe(),
                second.describe(),
                identifier.as_str(),
                first.file
            ),
            identifier.as_str(),
        )
        .at(second.location())
        .suggest(format!(
            "Give {} an identifier of its own, or remove that line",
            second.file
        ))
    }
}

#[async_trait]
impl Collector for SharedIdentifiers {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
            describes: Described::Project,
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let observer = Observer {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
        };
        let mut revision = Vec::new(); // bounded: `shared`.
        for shared in &self.shared {
            let issue = shared.issue();
            revision.push(issue.message.clone());
            observer.contribute(output, &self.project, issue).await?;
        }
        // bounded: `revision`.
        let revision: Vec<_> = revision.iter().map(String::as_str).collect();
        Ok(identity("page-identifiers-v1", &revision).into_string())
    }
}
