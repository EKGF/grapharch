//! The Turtle `@prefix` directives of a website's RDF source files, as
//! display bindings below each ontology's preferred namespace. They are read
//! from the files themselves: a parser keeps no prefix in the collected
//! graph. Two files binding one prefix to different namespaces is a
//! [`PrefixConflict`], never resolved by picking one.
use {
    anyhow::Result,
    oxrdfio::{RdfFormat, RdfParser},
    std::{collections::BTreeMap, fmt, path::Path},
};

/// Most prefix directives read from one website's source files.
const PREFIX_BUDGET: usize = 512;

/// One prefix bound to two namespaces, or one namespace given two preferred
/// prefixes, by sources of the same authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrefixConflict {
    pub(crate) prefix: String,
    /// The first namespace and where it is declared.
    pub(crate) first:  (String, String),
    /// The conflicting namespace and where it is declared.
    pub(crate) second: (String, String),
}

impl PrefixConflict {
    /// The stable diagnostic code of a prefix conflict.
    pub(crate) const CODE: &'static str = "conflicting-namespace-prefix";
}

impl fmt::Display for PrefixConflict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: prefix {} is bound to <{}> in {} and to <{}> in {}; declare \
             one vann:preferredNamespacePrefix or rename one prefix",
            Self::CODE,
            self.prefix,
            self.first.0,
            self.first.1,
            self.second.0,
            self.second.1
        )
    }
}

impl std::error::Error for PrefixConflict {}

/// Prefix to namespace and the file that declares it.
#[derive(Debug, Default)]
pub(crate) struct SourcePrefixes(BTreeMap<String, (String, String)>);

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
            let text = tokio::fs::read(path).await?;
            let mut parser = RdfParser::from_format(format)
                .lenient()
                .for_slice(text.as_slice());
            for quad in &mut parser {
                quad?;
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
        for (prefix, namespace, file) in declarations {
            match found.get(prefix) {
                Some((bound, _)) if bound == namespace => {},
                Some((bound, first)) => {
                    return Err(PrefixConflict {
                        prefix: prefix.to_owned(),
                        first:  (bound.clone(), first.clone()),
                        second: (namespace.to_owned(), file.to_owned()),
                    }
                    .into());
                },
                None => {
                    found.insert(
                        prefix.to_owned(),
                        (namespace.to_owned(), file.to_owned()),
                    );
                },
            }
        }
        Ok(Self(found))
    }

    /// Prefix and namespace pairs.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(prefix, (namespace, _))| {
            (prefix.as_str(), namespace.as_str())
        })
    }
}
