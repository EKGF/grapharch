//! Pages in two formats that claim one address, such as `quay.md` and
//! `quay.mdx`. The Markdown page is published and the other reported.
use {
    super::{PageFormat, route, source_path},
    crate::{
        Collector,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        writer::ContributionStream,
    },
    anyhow::Result,
    async_trait::async_trait,
    oxrdf::NamedNode,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
};

/// An MDX page whose address belongs to another page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedAddress {
    dropped: String,
    kept:    String,
}

impl ClaimedAddress {
    /// Take the MDX pages whose address another of the `files` beneath
    /// `root` claims from them. A Markdown page goes before an MDX page, and
    /// then the first in path order.
    pub fn take(root: &Path, files: &mut Vec<PathBuf>) -> Result<Vec<Self>> {
        let mut pages = Vec::new(); // bounded: the files.
        for path in files.iter() {
            if let Some(format) = PageFormat::of(path) {
                pages.push((format, source_path(root, path)?));
            }
        }
        pages.sort();
        let mut claims = BTreeMap::new(); // bounded: the files.
        let mut taken = Vec::new(); // bounded: the files.
        for (format, source) in pages {
            // A path that makes no route is reported where it is published.
            let Ok(address) = route(&source, None) else {
                continue
            };
            match (format, claims.get(&address)) {
                (PageFormat::Mdx, Some(kept)) => {
                    taken.push(Self {
                        dropped: source,
                        kept:    String::clone(kept),
                    })
                },
                (_, Some(_)) => {},
                (_, None) => {
                    claims.insert(address, source);
                },
            }
        }
        if !taken.is_empty() {
            files.retain(|path| {
                source_path(root, path).map_or(true, |source| {
                    !taken.iter().any(|claim| claim.dropped == source)
                })
            });
        }
        Ok(taken)
    }

    /// The collector that reports this as a quality issue of `project`.
    pub fn report(self, project: &NamedNode) -> ClaimedAddressReport {
        let processor = identity("page-discovery", &[
            project.as_str(),
            &self.dropped,
            &self.kept,
        ]);
        ClaimedAddressReport {
            project: project.clone(),
            processor,
            claim: self,
        }
    }
}

/// Reports one page that is not published.
pub struct ClaimedAddressReport {
    project:   NamedNode,
    processor: NamedNode,
    claim:     ClaimedAddress,
}

#[async_trait]
impl Collector for ClaimedAddressReport {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.project.as_str(),
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let ClaimedAddress { dropped, kept } = &self.claim;
        let issue = Diagnostic::new(
            Severity::Warning,
            "page-address-claimed",
            format!(
                "{dropped} is not published, because {kept} has the same \
                 address."
            ),
            self.project.as_str(),
        )
        .at(SourceLocation::file(dropped))
        .suggest("Rename one of the two files, or remove it");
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

#[cfg(test)]
mod tests {
    use {
        super::ClaimedAddress,
        std::path::{Path, PathBuf},
    };

    #[test]
    fn a_markdown_page_keeps_its_address_in_any_order() {
        let names = [
            "a/quay.mdx",
            "a/quay.md",
            "b/index.mdx",
            "b/README.md",
            "c/index.mdx",
            "c/README.mdx",
            "alone.mdx",
            "quay.png",
        ];
        for turn in 0..names.len() {
            let mut files: Vec<PathBuf> = names
                .iter()
                .cycle()
                .skip(turn)
                .take(names.len())
                .map(|name| Path::new("docs").join(name))
                .collect();
            let taken = ClaimedAddress::take(Path::new("docs"), &mut files)
                .unwrap()
                .into_iter()
                .map(|claim| (claim.dropped, claim.kept))
                .collect::<Vec<_>>();
            assert_eq!(taken, [
                ("a/quay.mdx".to_owned(), "a/quay.md".to_owned()),
                ("b/index.mdx".into(), "b/README.md".into()),
                ("c/index.mdx".into(), "c/README.mdx".into()),
            ]);
            assert_eq!(files.len(), 5);
        }
    }
}
