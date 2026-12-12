//! Which files are schemas, in which language, at which modelling level.
use {
    crate::publication::core::namespace::term,
    oxrdf::NamedNode,
    std::path::Path,
};

/// A schema language recognised from a file's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchemaLanguage {
    SqlDdl,
    JsonSchema,
    Avro,
    Protobuf,
    GraphQl,
    Xsd,
    OpenApi,
    Dbt,
    Prisma,
    /// Django or SQLAlchemy model classes in Python.
    PythonOrm,
}

/// How abstract a schema is, where the language makes it evident.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelingLevel {
    Physical,
    Unknown,
}

impl ModelingLevel {
    pub(crate) fn iri(self) -> NamedNode {
        term(match self {
            Self::Physical => "PhysicalLevel",
            Self::Unknown => "UnknownLevel",
        })
    }
}

impl SchemaLanguage {
    /// The language of a repository-relative path, or `None`.
    pub(crate) fn of(relative: &Path) -> Option<Self> {
        if relative.components().any(|part| {
            part.as_os_str().to_str().is_some_and(|part| {
                part.starts_with('.') ||
                    matches!(part, "node_modules" | "target" | "vendor")
            })
        }) {
            return None;
        }
        let name = relative.file_name()?.to_str()?.to_ascii_lowercase();
        let extension = relative
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let in_models = relative
            .components()
            .any(|part| part.as_os_str() == "models");
        Some(match extension.as_deref()? {
            "sql" | "ddl" => Self::SqlDdl,
            "json" if name.ends_with(".schema.json") => Self::JsonSchema,
            "avsc" => Self::Avro,
            "proto" => Self::Protobuf,
            "graphql" | "graphqls" | "gql" => Self::GraphQl,
            "xsd" => Self::Xsd,
            "prisma" => Self::Prisma,
            "yaml" | "yml" | "json"
                if name.starts_with("openapi") ||
                    name.starts_with("swagger") =>
            {
                Self::OpenApi
            },
            "yml" | "yaml" if in_models => Self::Dbt,
            "py" if name == "models.py" || in_models => Self::PythonOrm,
            _ => return None,
        })
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SqlDdl => "SQL DDL",
            Self::JsonSchema => "JSON Schema",
            Self::Avro => "Avro schema",
            Self::Protobuf => "Protocol Buffers",
            Self::GraphQl => "GraphQL SDL",
            Self::Xsd => "XML Schema",
            Self::OpenApi => "OpenAPI components",
            Self::Dbt => "dbt models",
            Self::Prisma => "Prisma schema",
            Self::PythonOrm => "Python ORM models",
        }
    }

    /// DDL, dbt models and ORM models declare database tables; the other
    /// languages do not say whether they model concepts, logical records or
    /// storage.
    pub(crate) fn level(self) -> ModelingLevel {
        match self {
            Self::SqlDdl | Self::Dbt | Self::Prisma | Self::PythonOrm => {
                ModelingLevel::Physical
            },
            _ => ModelingLevel::Unknown,
        }
    }

    /// Whether the language is read structurally, as a whole document.
    pub(crate) fn structured(self) -> bool {
        matches!(
            self,
            Self::JsonSchema |
                Self::Avro |
                Self::Xsd |
                Self::OpenApi |
                Self::Dbt
        )
    }
}
