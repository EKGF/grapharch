//! The Turtle `@prefix` directives of a website's RDF source files, as
//! display bindings below each ontology's preferred namespace. They are read
//! from the files themselves: a parser keeps no prefix in the collected
//! graph. Two files binding one prefix to different namespaces is a
//! [`PrefixConflict`], never resolved by picking one: the prefix binds
//! nothing and the conflict is a quality issue.
use {
    crate::publication::diagnostics::{Diagnostic, Severity},
    anyhow::Result,
    oxrdfio::{RdfFormat, RdfParser},
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt,
        path::Path,
    },
};

/// Most prefix directives read from one website's source files.
const PREFIX_BUDGET: usize = 512;

/// One prefix bound to several namespaces, or one namespace given several
/// preferred prefixes. The prefix is withdrawn: IRIs in its namespaces are
/// shown in full, and the conflict is a quality issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PrefixConflict {
    pub(crate) prefix:   String,
    /// Each namespace and where it is bound.
    // bounded: the declaration budget.
    pub(crate) bindings: BTreeMap<String, BTreeSet<String>>,
}

impl PrefixConflict {
    /// The stable diagnostic code of a prefix conflict.
    pub(crate) const CODE: &'static str = "conflicting-namespace-prefix";

    /// The quality issue: every namespace written out in full.
    pub(crate) fn issue(&self) -> Diagnostic {
        Diagnostic::new(
            Severity::Warning,
            Self::CODE,
            format!(
                "{self}; IRIs in these namespaces are shown in full instead \
                 of with the prefix"
            ),
            self.prefix.as_str(),
        )
        .suggest(
            "Bind each prefix to one namespace: rename the other prefixes, or \
             declare one vann:preferredNamespacePrefix",
        )
    }
}

impl fmt::Display for PrefixConflict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "prefix {} is bound to", self.prefix)?;
        for (index, (namespace, origins)) in self.bindings.iter().enumerate() {
            let separator = if index == 0 { " " } else { ", " };
            let origins: Vec<_> = origins.iter().map(String::as_str).collect();
            write!(
                formatter,
                "{separator}<{namespace}> in {}",
                origins.join(" and ")
            )?;
        }
        Ok(())
    }
}

/// The prefix conflicts found while binding namespaces, by prefix.
#[derive(Debug, Clone, Default)]
pub(crate) struct PrefixConflicts(
    // bounded: the declaration budget.
    BTreeMap<String, PrefixConflict>,
);

impl PrefixConflicts {
    /// Record that `prefix` is bound to `namespace` at `origin` in a
    /// conflict.
    pub(crate) fn record(
        &mut self,
        prefix: &str,
        namespace: &str,
        origin: &str,
    ) {
        self.0
            .entry(prefix.to_owned())
            .or_insert_with(|| {
                PrefixConflict {
                    prefix: prefix.to_owned(),
                    ..Default::default()
                }
            })
            .bindings
            .entry(namespace.to_owned())
            .or_default()
            .insert(origin.to_owned());
    }

    /// Whether `prefix` is withdrawn by a conflict.
    pub(crate) fn withdraws(&self, prefix: &str) -> bool {
        self.0.contains_key(prefix)
    }

    /// Add `other`'s conflicts.
    pub(crate) fn merge(&mut self, other: &Self) {
        for conflict in other.0.values() {
            for (namespace, origins) in &conflict.bindings {
                for origin in origins {
                    self.record(&conflict.prefix, namespace, origin);
                }
            }
        }
    }

    /// One quality issue per conflicting prefix.
    pub(crate) fn issues(&self) -> Vec<Diagnostic> {
        self.0.values().map(PrefixConflict::issue).collect()
    }
}

/// Prefix to namespace and the file that declares it.
#[derive(Debug, Default)]
pub(crate) struct SourcePrefixes {
    // bounded: PREFIX_BUDGET declarations.
    found:     BTreeMap<String, (String, String)>,
    conflicts: PrefixConflicts,
}

impl SourcePrefixes {
    /// The prefix directives of `files` (path, relative name); only Turtle,
    /// TriG and N3 files have them. The default prefix is not a display
    /// prefix and is skipped.
    pub(crate) async fn read<'a>(
        files: impl IntoIterator<Item = (&'a Path, &'a str)>,
    ) -> Result<Self> {
        // bounded: PREFIX_BUDGET declarations.
        let mut declarations: Vec<(String, String, String)> = Vec::new();
        for (path, relative) in files {
            let Some(format) = path
                .extension()
                .and_then(|extension| extension.to_str())
                .and_then(RdfFormat::from_extension)
                .filter(|format| {
                    matches!(
                        format,
                        RdfFormat::Turtle | RdfFormat::TriG | RdfFormat::N3
                    )
                })
            else {
                continue;
            };
            let text = async_fs_io::read_bounded(
                path,
                crate::publication::collect::MAX_RDF_BYTES.try_into()?,
            )
            .await?;
            let mut parser = RdfParser::from_format(format)
                .lenient()
                .for_slice(text.as_slice());
            // An unparseable file is reported by its collector; the
            // directives before the error still count.
            for quad in &mut parser {
                if quad.is_err() {
                    break;
                }
            }
            for (prefix, namespace) in parser.prefixes() {
                if prefix.is_empty() {
                    continue;
                }
                declarations.push((
                    prefix.to_owned(),
                    namespace.to_owned(),
                    relative.to_owned(),
                ));
                anyhow::ensure!(
                    declarations.len() <= PREFIX_BUDGET,
                    "source prefix declaration budget exceeded"
                );
            }
        }
        Self::from_declarations(declarations.iter().map(
            |(prefix, namespace, file)| {
                (prefix.as_str(), namespace.as_str(), file.as_str())
            },
        ))
    }

    /// Prefixes from (prefix, namespace, file) declarations.
    pub(crate) fn from_declarations<'a>(
        declarations: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> Result<Self> {
        let mut found: BTreeMap<String, (String, String)> = BTreeMap::new();
        let mut conflicts = PrefixConflicts::default();
        for (prefix, namespace, file) in declarations {
            match found.get(prefix) {
                Some((bound, _)) if bound == namespace => {},
                Some((bound, first)) => {
                    conflicts.record(prefix, bound, first);
                    conflicts.record(prefix, namespace, file);
                },
                None => {
                    found.insert(
                        prefix.to_owned(),
                        (namespace.to_owned(), file.to_owned()),
                    );
                },
            }
        }
        found.retain(|prefix, _| !conflicts.withdraws(prefix));
        Ok(Self { found, conflicts })
    }

    /// The conflicting prefixes, which bind nothing.
    pub(crate) fn conflicts(&self) -> &PrefixConflicts { &self.conflicts }

    /// Prefix and namespace pairs.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.found.iter().map(|(prefix, (namespace, _))| {
            (prefix.as_str(), namespace.as_str())
        })
    }
}

#[cfg(test)]
mod tests {
    use {super::SourcePrefixes, crate::publication::collect::MAX_RDF_BYTES};

    #[tokio::test]
    async fn prefix_discovery_accepts_the_rdf_byte_limit() -> anyhow::Result<()>
    {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = directory.path().join("bounded.ttl");
        // bounded: one RDF source at the existing input budget.
        let mut bytes = b"@prefix test: <https://example.test/> .\n".to_vec();
        bytes.resize(MAX_RDF_BYTES as usize, b' ');
        async_fs_io::write_bytes(&path, &bytes).await?;
        let prefixes =
            SourcePrefixes::read([(path.as_path(), "bounded.ttl")]).await?;
        directory.remove().await?;
        assert_eq!(
            prefixes.found.get("test"),
            Some(&(
                "https://example.test/".to_owned(),
                "bounded.ttl".to_owned()
            ))
        );
        Ok(())
    }

    #[tokio::test]
    async fn prefix_discovery_rejects_oversized_rdf_sources()
    -> anyhow::Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = directory.path().join("oversized.ttl");
        // bounded: exactly one byte beyond the existing RDF input budget.
        let bytes = vec![b' '; MAX_RDF_BYTES as usize + 1];
        async_fs_io::write_bytes(&path, &bytes).await?;
        let result =
            SourcePrefixes::read([(path.as_path(), "oversized.ttl")]).await;
        directory.remove().await?;
        let error = result
            .expect_err("prefix discovery accepted an oversized RDF file");
        assert!(matches!(
            error.downcast_ref::<async_fs_io::FsError>(),
            Some(async_fs_io::FsError::InvalidRequest(_))
        ));
        Ok(())
    }
}
