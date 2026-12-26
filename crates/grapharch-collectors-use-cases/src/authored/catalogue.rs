//! The authored use cases of one subtree and how they relate. A page that is
//! no valid use case is left out; a relation to a use case that is not there
//! is left out of the page that states it.
use {
    super::{
        metadata::{Metadata, Relation},
        paths::Discovered,
    },
    anyhow::{Error, Result, anyhow},
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        source_file::SourceRoot,
    },
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    },
};

/// Most use cases on one ownership chain.
const MAX_DEPTH: usize = 32;

/// One valid page.
pub(super) struct Page {
    pub(super) input:    FileInput,
    pub(super) node:     NamedNode,
    /// The file, relative to the content directory.
    pub(super) path:     String,
    pub(super) metadata: Metadata,
    pub(super) revision: String,
    /// The relations of the page that are left out.
    // bounded: one parent and the reuse references of the page.
    pub(super) issues: Vec<Diagnostic>,
}

/// A file that describes no use case, and why.
pub(super) struct LeftOut {
    pub(super) processor: NamedNode,
    pub(super) source:    String,
    pub(super) cause:     Error,
}

/// Every page of the subtree.
#[derive(Default)]
pub(super) struct Catalogue {
    // bounded: the discovered pages, at most 256.
    pub(super) pages:    BTreeMap<String, Page>,
    // bounded: the discovered entries, at most 1024.
    pub(super) left_out: Vec<LeftOut>,
    /// The identities of the pages that are left out.
    absent:              BTreeSet<String>,
}

impl Catalogue {
    /// Read the pages of `found`, whose use cases belong to `processor`.
    pub(super) async fn read(
        project: &str,
        processor: &NamedNode,
        content: &Path,
        files: &SourceRoot,
        found: Discovered,
    ) -> Result<Self> {
        let owner = |id: &str| {
            identity("authored-use-case-collector", &[
                processor.as_str(),
                id,
            ])
        };
        let mut catalogue = Self::default();
        for (path, reason) in found.refused {
            let file = files.file(path);
            catalogue.left_out.push(LeftOut {
                processor: owner(file.name()),
                source:    file.name().to_owned(),
                cause:     anyhow!(reason),
            });
        }
        for (id, mut paths) in found.pages {
            if paths.len() > 1 {
                let names: Vec<_> = paths
                    .iter()
                    .map(|path| files.file(path).name().to_owned())
                    .collect(); // bounded: the files of one identity.
                for name in &names {
                    // The issues of the files differ, as each names the
                    // others.
                    let others: Vec<_> = names
                        .iter()
                        .filter(|other| *other != name)
                        .map(String::as_str)
                        .collect(); // bounded: as above.
                    catalogue.left_out.push(LeftOut {
                        processor: owner(&id),
                        source:    name.clone(),
                        cause:     anyhow!(
                            "use case /{id} is also described by {}",
                            others.join(", ")
                        ),
                    });
                }
                catalogue.absent.insert(id);
                continue;
            }
            let Some(path) = paths.pop() else {
                continue;
            };
            let relative = grapharch_core::page::source_path(content, &path)?;
            let processor_of_page = owner(&id);
            let input = FileInput::new(
                project,
                processor_of_page.as_str(),
                files.file(path),
            )?;
            match Metadata::read(&input, &id).await {
                Ok((metadata, revision)) => {
                    let node = identity("authored-use-case", &[
                        project,
                        processor.as_str(),
                        &id,
                    ]);
                    catalogue.pages.insert(id, Page {
                        input,
                        node,
                        path: relative,
                        metadata,
                        revision,
                        issues: Vec::new(),
                    });
                },
                Err(cause) => {
                    catalogue.left_out.push(LeftOut {
                        processor: processor_of_page,
                        source: input.source().to_owned(),
                        cause,
                    });
                    catalogue.absent.insert(id);
                },
            }
        }
        catalogue.relate();
        Ok(catalogue)
    }

    /// Leave out what cannot be shown, until the rest is one consistent
    /// whole.
    fn relate(&mut self) {
        self.drop_unknown(Relation::PartOf);
        self.break_cycles();
        while self.leave_out_deepest() {
            self.drop_unknown(Relation::PartOf);
        }
        self.drop_unknown(Relation::UsedIn);
    }

    /// Leave out the relations to use cases that are not there.
    fn drop_unknown(&mut self, relation: Relation) {
        let known: BTreeSet<_> = self.pages.keys().cloned().collect(); // bounded: the pages.
        for page in self.pages.values_mut() {
            let targets = page.metadata.targets_mut(relation);
            let unknown: Vec<_> = targets
                .iter()
                .filter(|target| !known.contains(*target))
                .cloned()
                .collect(); // bounded: the references of one page.
            targets.retain(|target| known.contains(target));
            for target in unknown {
                let why = if self.absent.contains(&target) {
                    "whose page is left out"
                } else {
                    "which no page describes"
                };
                page.report(
                    relation.unknown(),
                    format!("It is {} /{target}, {why}", relation.words()),
                    format!("Correct {} or that page", relation.field()),
                );
            }
        }
    }

    /// Show a use case that is part of itself at the top.
    fn break_cycles(&mut self) {
        let ids: Vec<_> = self.pages.keys().cloned().collect(); // bounded: the pages.
        for id in ids {
            let mut seen = BTreeSet::new(); // bounded: the pages.
            let mut current = self.parent(&id);
            while let Some(parent) = current {
                if parent == id {
                    let page =
                        self.pages.get_mut(&id).expect("a page of the map");
                    page.metadata.targets_mut(Relation::PartOf).clear();
                    page.report(
                        "use-case-parent-cycle",
                        "It is, through its parents, part of itself".into(),
                        "Remove one is-part-of of the cycle".into(),
                    );
                    break;
                }
                if !seen.insert(parent.to_owned()) {
                    break;
                }
                current = self.parent(parent);
            }
        }
    }

    /// Leave out the use cases just beyond the deepest level there is room
    /// for, if any.
    fn leave_out_deepest(&mut self) -> bool {
        let beyond: Vec<_> = self
            .pages
            .keys()
            .filter(|id| self.depth(id) == MAX_DEPTH + 1)
            .cloned()
            .collect(); // bounded: the pages.
        for id in &beyond {
            if let Some(page) = self.pages.remove(id) {
                self.left_out.push(LeftOut {
                    processor: page.input.collector.clone(),
                    source:    page.input.source().to_owned(),
                    cause:     anyhow!(
                        "use-case ownership depth exceeds {MAX_DEPTH}"
                    ),
                });
                self.absent.insert(id.clone());
            }
        }
        !beyond.is_empty()
    }

    /// How many use cases the ownership chain of `id` has. Without cycles.
    fn depth(&self, id: &str) -> usize {
        std::iter::successors(Some(id), |id| self.parent(id)).count()
    }

    fn parent(&self, id: &str) -> Option<&str> {
        self.pages
            .get(id)?
            .metadata
            .parent
            .first()
            .map(String::as_str)
    }
}

impl Page {
    fn report(&mut self, code: &str, message: String, fix: String) {
        let source = self.input.source();
        self.issues.push(
            Diagnostic::new(Severity::Error, code, message, source)
                .at(SourceLocation::file(source))
                .suggest(fix),
        );
    }
}
