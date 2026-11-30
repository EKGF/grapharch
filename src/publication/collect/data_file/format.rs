//! Which repository files are data, and their media types.
use std::path::Path;

/// The data formats recorded as distributions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataFormat {
    Turtle,
    NTriples,
    NQuads,
    TriG,
    JsonLd,
    RdfXml,
    Csv,
    Tsv,
    Parquet,
    Xlsx,
    Ods,
    Json,
    JsonLines,
    Xml,
    Avro,
    Orc,
}

/// File names that configure tools rather than hold data.
const CONFIGURATION: [&str; 22] = [
    "package.json",
    "package-lock.json",
    "composer.json",
    "jsconfig.json",
    "renovate.json",
    "lerna.json",
    "turbo.json",
    "deno.json",
    "vercel.json",
    "app.json",
    "manifest.json",
    "nx.json",
    "biome.json",
    "angular.json",
    "pom.xml",
    "build.xml",
    "phpunit.xml",
    "AndroidManifest.xml",
    "grapharch.ttl",
    "project.ttl",
    "catalog-v001.xml",
    "Directory.Build.props.xml",
];

/// Directories whose files are never data.
const SKIPPED_DIRECTORIES: [&str; 3] = ["node_modules", "target", "vendor"];

impl DataFormat {
    /// The format of a repository-relative path, or `None` for code,
    /// documentation, configuration and other non-data files.
    pub(crate) fn of(relative: &Path) -> Option<Self> {
        let name = relative.file_name()?.to_str()?;
        let hidden = relative.components().any(|part| {
            part.as_os_str().to_str().is_some_and(|part| {
                part.starts_with('.') || SKIPPED_DIRECTORIES.contains(&part)
            })
        });
        if hidden ||
            CONFIGURATION.contains(&name) ||
            (name.starts_with("tsconfig") && name.ends_with(".json")) ||
            name.ends_with(".schema.json")
        {
            return None;
        }
        let extension = relative.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "ttl" => Self::Turtle,
            "nt" => Self::NTriples,
            "nq" => Self::NQuads,
            "trig" => Self::TriG,
            "jsonld" => Self::JsonLd,
            "rdf" | "owl" => Self::RdfXml,
            "csv" => Self::Csv,
            "tsv" | "tab" => Self::Tsv,
            "parquet" => Self::Parquet,
            "xlsx" => Self::Xlsx,
            "ods" => Self::Ods,
            "json" => Self::Json,
            "jsonl" | "ndjson" => Self::JsonLines,
            "xml" => Self::Xml,
            "avro" => Self::Avro,
            "orc" => Self::Orc,
            _ => return None,
        })
    }

    /// The IANA media type.
    pub(crate) fn media_type(self) -> &'static str {
        match self {
            Self::Turtle => "text/turtle",
            Self::NTriples => "application/n-triples",
            Self::NQuads => "application/n-quads",
            Self::TriG => "application/trig",
            Self::JsonLd => "application/ld+json",
            Self::RdfXml => "application/rdf+xml",
            Self::Csv => "text/csv",
            Self::Tsv => "text/tab-separated-values",
            Self::Parquet => "application/vnd.apache.parquet",
            Self::Xlsx => {
                "application/vnd.openxmlformats-officedocument.spreadsheetml.\
                 sheet"
            },
            Self::Ods => "application/vnd.oasis.opendocument.spreadsheet",
            Self::Json => "application/json",
            Self::JsonLines => "application/jsonl",
            Self::Xml => "application/xml",
            Self::Avro => "application/vnd.apache.avro",
            Self::Orc => "application/vnd.apache.orc",
        }
    }

    /// The `dcat:mediaType` IRI.
    pub(crate) fn media_type_iri(self) -> String {
        format!(
            "https://www.iana.org/assignments/media-types/{}",
            self.media_type()
        )
    }

    /// The name readers know the format by.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Turtle => "Turtle",
            Self::NTriples => "N-Triples",
            Self::NQuads => "N-Quads",
            Self::TriG => "TriG",
            Self::JsonLd => "JSON-LD",
            Self::RdfXml => "RDF/XML",
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Parquet => "Parquet",
            Self::Xlsx => "XLSX",
            Self::Ods => "ODS",
            Self::Json => "JSON",
            Self::JsonLines => "JSON Lines",
            Self::Xml => "XML",
            Self::Avro => "Avro",
            Self::Orc => "ORC",
        }
    }

    /// The RDF syntax, for formats whose statements are counted. JSON-LD is
    /// not: its statements depend on contexts, which are never fetched, so
    /// it is previewed by its JSON keys.
    pub(crate) fn rdf(self) -> Option<oxrdfio::RdfFormat> {
        use oxrdfio::RdfFormat;
        match self {
            Self::Turtle => Some(RdfFormat::Turtle),
            Self::NTriples => Some(RdfFormat::NTriples),
            Self::NQuads => Some(RdfFormat::NQuads),
            Self::TriG => Some(RdfFormat::TriG),
            Self::RdfXml => Some(RdfFormat::RdfXml),
            _ => None,
        }
    }
}
