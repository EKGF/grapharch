//! What a data file is, recognised from its format, its path and the
//! top-level fields of its preview. Nothing more of the file is read.
use {
    super::{DataFormat, preview::Preview},
    grapharch_core::distribution_kind::DistributionKind,
};

/// Directory names that hold the files of CloudFormation stacks.
const CLOUDFORMATION_DIRECTORIES: [&str; 3] =
    ["cloudformation", "cloud-formation", "cfn"];
/// File names that hold settings, besides those ending in `.config.json`
/// or `.config.xml`.
const CONFIGURATION_NAMES: [&str; 6] = [
    "config.json",
    "config.xml",
    "configuration.json",
    "configuration.xml",
    "settings.json",
    "settings.xml",
];

/// What the collector knows of one file when it decides the file's kind.
pub(super) struct Signals<'a> {
    pub(super) relative: &'a str,
    pub(super) format:   DataFormat,
    pub(super) preview:  &'a Preview,
}

impl Signals<'_> {
    /// The file's kind: a recognised purpose, or the family of its format.
    pub(super) fn kind(&self) -> DistributionKind {
        match self.format {
            DataFormat::Turtle |
            DataFormat::NTriples |
            DataFormat::NQuads |
            DataFormat::TriG |
            DataFormat::JsonLd |
            DataFormat::RdfXml => DistributionKind::RdfData,
            DataFormat::Csv |
            DataFormat::Tsv |
            DataFormat::Parquet |
            DataFormat::Xlsx |
            DataFormat::Ods |
            DataFormat::Avro |
            DataFormat::Orc => DistributionKind::Table,
            DataFormat::Json if self.cloudformation() => {
                DistributionKind::CloudFormation
            },
            DataFormat::Json if self.api_description() => {
                DistributionKind::ApiDescription
            },
            DataFormat::Json | DataFormat::Xml if self.configuration() => {
                DistributionKind::Configuration
            },
            DataFormat::Json | DataFormat::JsonLines => {
                DistributionKind::JsonDocument
            },
            DataFormat::Xml => DistributionKind::XmlDocument,
        }
    }

    fn has_field(&self, name: &str) -> bool {
        self.preview.fields.iter().any(|field| field.name == name)
    }

    /// A template declares its format version; a parameter file is a list
    /// of key and value pairs; other files of a stack, such as its tags,
    /// are known by their directory.
    fn cloudformation(&self) -> bool {
        self.has_field("AWSTemplateFormatVersion") ||
            (self.has_field("ParameterKey") &&
                self.has_field("ParameterValue")) ||
            self.directories().any(|directory| {
                CLOUDFORMATION_DIRECTORIES
                    .iter()
                    .any(|known| directory.eq_ignore_ascii_case(known))
            })
    }

    /// The version field that each of these description formats requires.
    fn api_description(&self) -> bool {
        ["openapi", "swagger", "asyncapi"]
            .iter()
            .any(|field| self.has_field(field))
    }

    fn configuration(&self) -> bool {
        let name = self.name().to_ascii_lowercase();
        name.ends_with(".config.json") ||
            name.ends_with(".config.xml") ||
            CONFIGURATION_NAMES.contains(&name.as_str())
    }

    fn name(&self) -> &str {
        self.relative.rsplit('/').next().unwrap_or(self.relative)
    }

    /// The directories of the path, outermost first.
    fn directories(&self) -> impl Iterator<Item = &str> {
        let mut segments = self.relative.rsplit('/');
        segments.next();
        segments.rev()
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{super::preview::Preview, *},
        std::path::Path,
    };

    fn kind(relative: &str, fields: &[&str]) -> DistributionKind {
        let preview =
            Preview::of_names(fields.iter().map(|name| (*name).to_owned()));
        Signals {
            relative,
            format: DataFormat::of(Path::new(relative)).expect("a data file"),
            preview: &preview,
        }
        .kind()
    }

    #[test]
    fn a_file_is_recognised_by_its_fields_its_path_or_its_format() {
        use DistributionKind::*;
        for (relative, fields, expected) in [
            (
                "infra/stack.json",
                &["AWSTemplateFormatVersion", "Resources"][..],
                CloudFormation,
            ),
            (
                "deploy/params.json",
                &["ParameterKey", "ParameterValue"],
                CloudFormation,
            ),
            (
                "apis/viewer/CloudFormation/tags/defaults.json",
                &["Team"],
                CloudFormation,
            ),
            // A directory that only starts with the name is not one.
            (
                "cloudformation-notes/list.json",
                &["a"],
                JsonDocument,
            ),
            // The file's own name is not a directory.
            ("cfn.json", &["a"], JsonDocument),
            (
                "api/petstore.json",
                &["openapi", "info", "paths"],
                ApiDescription,
            ),
            ("c3.config.json", &["port"], Configuration),
            ("app/settings.xml", &[], Configuration),
            ("post-releases.json", &["releases"], JsonDocument),
            ("records.jsonl", &["id"], JsonDocument),
            ("feeds/catalog.xml", &[], XmlDocument),
            ("data/berths.csv", &["berth_no"], Table),
            ("data/berths.parquet", &[], Table),
            ("ontology/harbour.ttl", &[], RdfData),
            ("cloudformation/model.ttl", &[], RdfData),
            ("example.jsonld", &["@context"], RdfData),
        ] {
            assert_eq!(kind(relative, fields), expected, "{relative}");
        }
    }
}
