//! The prefixes that a website's RDF source files declare, as
//! display bindings below each ontology's preferred namespace. They are read
//! from the files themselves: a parser keeps no prefix in the collected
//! graph. Two files binding one prefix to different namespaces is a
//! `PrefixConflict`, never resolved by picking one: the prefix binds
//! nothing and the conflict is a quality issue.
use {
    crate::{prefix_declarations::Declarations, prefix_limit::PrefixLimit},
    anyhow::Result,
    grapharch_core::diagnostics::{Diagnostic, Severity},
    grapharch_rdf_io::rdf::{RdfDocument, RdfSyntax},
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt,
        path::Path,
    },
};

/// The base IRI of every file: a namespace given relative to its file is no
/// display namespace, so no file's own location may appear in it.
const BASE: &str = "urn:grapharch:source-prefixes";

/// One prefix bound to several namespaces, or one namespace given several
/// preferred prefixes. The prefix is withdrawn: IRIs in its namespaces are
/// shown in full, and the conflict is a quality issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PrefixConflict {
    pub(crate) prefix:   String,
    /// Each namespace and where it is bound.
    // bounded: the source prefix limit.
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

/// The prefix conflicts and the refused declarations found while binding
/// namespaces.
#[derive(Debug, Clone, Default)]
pub struct PrefixConflicts {
    // bounded: the source prefix limit.
    prefixes: BTreeMap<String, PrefixConflict>,
    /// Why declarations are not applied.
    // bounded: the declarations read for one publication.
    refused: BTreeSet<String>,
}

impl PrefixConflicts {
    /// Record that `prefix` is bound to `namespace` at `origin` in a
    /// conflict.
    pub(crate) fn record(
        &mut self,
        prefix: &str,
        namespace: &str,
        origin: &str,
    ) {
        self.prefixes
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
        self.prefixes.contains_key(prefix)
    }

    /// Add `other`'s conflicts.
    pub(crate) fn merge(&mut self, other: &Self) {
        self.refused.extend(other.refused.iter().cloned());
        for conflict in other.prefixes.values() {
            for (namespace, origins) in &conflict.bindings {
                for origin in origins {
                    self.record(&conflict.prefix, namespace, origin);
                }
            }
        }
    }

    /// Record a declaration that binds nothing, and why.
    pub(crate) fn refuse(&mut self, declaration: String) {
        self.refused.insert(declaration);
    }

    /// One quality issue per conflicting prefix and refused declaration.
    pub fn issues(&self) -> Vec<Diagnostic> {
        self.prefixes
            .values()
            .map(PrefixConflict::issue)
            .chain(self.refused.iter().map(|declaration| {
                Diagnostic::new(
                    Severity::Error,
                    "invalid-namespace-declaration",
                    format!("{declaration}; the declaration is not used"),
                    "namespaces",
                )
                .suggest(
                    "State the prefix as text without spaces, and the \
                     namespace as the text of an absolute IRI",
                )
            }))
            .collect()
    }
}

/// Prefix to namespace and the file that declares it.
#[derive(Debug, Default)]
pub struct SourcePrefixes {
    // bounded: the source prefix limit.
    found:     BTreeMap<String, (String, String)>,
    conflicts: PrefixConflicts,
}

impl SourcePrefixes {
    /// The prefixes that `files` (path, relative name) declare: the
    /// directives of Turtle, TriG and N3 files, and the namespace
    /// declarations of RDF/XML files. The default prefix is not a display
    /// prefix and is skipped. A binding counts once towards `limit`, however
    /// many files repeat it.
    pub async fn read<'a>(
        files: impl IntoIterator<Item = (&'a Path, &'a str)>,
        limit: PrefixLimit,
    ) -> Result<Self> {
        let mut declarations = Declarations::default();
        for (path, relative) in files {
            let Some(syntax) = RdfSyntax::from_path(path).filter(|syntax| {
                matches!(
                    syntax,
                    RdfSyntax::Turtle |
                        RdfSyntax::TriG |
                        RdfSyntax::N3 |
                        RdfSyntax::RdfXml
                )
            }) else {
                continue;
            };
            // A file above the limit contributes no statements that a prefix
            // could shorten; its collector reports it.
            if async_fs_io::metadata(path).await?.len() >
                grapharch_rdf_io::MAX_RDF_BYTES
            {
                continue;
            }
            let text = async_fs_io::read_bounded(
                path,
                grapharch_rdf_io::MAX_RDF_BYTES.try_into()?,
            )
            .await?;
            let mut statements =
                RdfDocument::new(&text, syntax, BASE).reader()?;
            // An unparseable file is reported by its collector; the
            // directives before the error still count.
            while let Ok(Some(_)) = statements.next_quad().await {}
            for (prefix, namespace) in statements.prefixes().iter() {
                if prefix.is_empty() {
                    continue;
                }
                declarations.declare(prefix, namespace, relative);
            }
            if declarations.is_full() {
                break;
            }
        }
        Ok(Self::from(declarations.within(limit)?))
    }

    /// Prefixes from (prefix, namespace, file) declarations.
    #[cfg(test)]
    pub(crate) fn from_declarations<'a>(
        sources: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> Self {
        let mut declarations = Declarations::default();
        for (prefix, namespace, file) in sources {
            declarations.declare(prefix, namespace, file);
        }
        Self::from(declarations)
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

impl From<Declarations> for SourcePrefixes {
    /// A prefix bound to one namespace is found; one bound to several is a
    /// conflict.
    fn from(declarations: Declarations) -> Self {
        let mut prefixes = Self::default();
        for (prefix, mut namespaces) in declarations.into_prefixes() {
            if namespaces.len() > 1 {
                for (namespace, declarers) in &namespaces {
                    prefixes.conflicts.record(
                        &prefix,
                        namespace,
                        &declarers.to_string(),
                    );
                }
            } else if let Some((namespace, declarers)) = namespaces.pop_first()
            {
                prefixes
                    .found
                    .insert(prefix, (namespace, declarers.first().to_owned()));
            }
        }
        prefixes
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{PrefixLimit, SourcePrefixes},
        grapharch_rdf_io::MAX_RDF_BYTES,
    };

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
        let prefixes = SourcePrefixes::read(
            [(path.as_path(), "bounded.ttl")],
            PrefixLimit::DEFAULT,
        )
        .await?;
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
    async fn prefix_discovery_skips_oversized_rdf_sources() -> anyhow::Result<()>
    {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = directory.path().join("oversized.ttl");
        // bounded: exactly one byte beyond the existing RDF input budget.
        let mut bytes = b"@prefix test: <https://example.test/> .\n".to_vec();
        bytes.resize(MAX_RDF_BYTES as usize + 1, b' ');
        async_fs_io::write_bytes(&path, &bytes).await?;
        let prefixes = SourcePrefixes::read(
            [(path.as_path(), "oversized.ttl")],
            PrefixLimit::DEFAULT,
        )
        .await;
        directory.remove().await?;
        assert!(prefixes?.found.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_file_relative_namespace_is_no_conflict_and_an_error_keeps_the_rest()
    -> anyhow::Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        // bounded: two fixture files.
        let mut paths = Vec::new();
        for name in ["a.ttl", "b.trig"] {
            let path = directory.path().join(name);
            async_fs_io::write_bytes(
                &path,
                b"@prefix own: <#> .\n@prefix ex: <https://example.org/> .\n\
                  ex:s ex:p .\n@prefix late: <https://example.org/late/> .",
            )
            .await?;
            paths.push((path, name));
        }
        let prefixes = SourcePrefixes::read(
            paths.iter().map(|(path, name)| (path.as_path(), *name)),
            PrefixLimit::DEFAULT,
        )
        .await;
        directory.remove().await?;
        let prefixes = prefixes?;
        assert!(prefixes.conflicts().issues().is_empty());
        assert_eq!(prefixes.found["ex"].0, "https://example.org/");
        assert!(!prefixes.found.contains_key("late"));
        assert!(!prefixes.found["own"].0.contains("a.ttl"));
        Ok(())
    }

    #[test]
    fn a_conflict_names_a_file_of_each_namespace_and_counts_the_rest() {
        let prefixes = SourcePrefixes::from_declarations([
            ("form", "https://example.org/form#", "a.ttl"),
            ("form", "https://example.org/form#", "b.ttl"),
            ("form", "https://example.org/forms#", "c.ttl"),
            ("form", "https://example.org/form#", "d.ttl"),
        ]);
        let issues = prefixes.conflicts().issues();
        assert_eq!(issues.len(), 1);
        for origin in [
            "<https://example.org/form#> in a.ttl and 2 other files",
            "<https://example.org/forms#> in c.ttl",
        ] {
            assert!(
                issues[0].message.contains(origin),
                "{}",
                issues[0].message
            );
        }
        assert!(prefixes.found.is_empty());
    }
}
