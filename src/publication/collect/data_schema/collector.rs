//! One schema file as a `ga:DataSchema` with its entities.
use {
    super::{SchemaLanguage, extract, model::Schema},
    crate::publication::{
        RDF_TYPE,
        collect::{Collector, SourceIdentity},
        dataset::identity,
        term,
        writer::ContributionStream,
    },
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
    tokio::io::AsyncReadExt,
};

const PROCESSOR: &str = "urn:grapharch:data-schemas";
/// Most bytes of one schema file read.
const MAX_SCHEMA_BYTES: u64 = 1024 * 1024;
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// Collects one schema file; nothing is recorded when it declares no entity.
pub(crate) struct SchemaFile {
    project:  NamedNode,
    path:     PathBuf,
    relative: String,
    language: SchemaLanguage,
}

impl SchemaFile {
    /// The collector for `path`, or `None` when it is not a schema file.
    pub(crate) fn new(
        project: &NamedNode,
        root: &Path,
        path: &Path,
    ) -> Result<Option<Self>> {
        let relative =
            crate::publication::collect::page::source_path(root, path)?;
        Ok(
            SchemaLanguage::of(Path::new(&relative)).map(|language| {
                Self {
                    project: project.clone(),
                    path: path.to_owned(),
                    relative,
                    language,
                }
            }),
        )
    }

    pub(crate) fn schema(project: &NamedNode, relative: &str) -> NamedNode {
        identity("data-schema", &[project.as_str(), relative])
    }

    fn source(&self) -> Result<&str> {
        self.path.to_str().with_context(|| {
            format!(
                "schema path is not UTF-8: {}",
                self.path.display()
            )
        })
    }

    /// The file's text, at most `MAX_SCHEMA_BYTES`, and whether it is cut.
    async fn text(&self) -> Result<(String, bool)> {
        let file = async_fs_io::AsyncFile::open(&self.path).await?;
        let mut bytes = Vec::new(); // bounded: MAX_SCHEMA_BYTES + 1.
        file.take(MAX_SCHEMA_BYTES + 1)
            .read_to_end(&mut bytes)
            .await?;
        let cut = bytes.len() as u64 > MAX_SCHEMA_BYTES;
        ensure!(
            !cut || !self.language.structured(),
            "{} exceeds the {MAX_SCHEMA_BYTES} byte budget for a {} document",
            self.relative,
            self.language.label()
        );
        bytes.truncate(MAX_SCHEMA_BYTES as usize);
        let valid = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(error) if cut && error.error_len().is_none() => {
                error.valid_up_to()
            },
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("{} is not UTF-8", self.relative))
            },
        };
        bytes.truncate(valid);
        Ok((String::from_utf8(bytes)?, cut))
    }

    fn extract(&self, text: &str) -> Result<Schema> {
        let stem = Path::new(&self.relative)
            .file_name()
            .and_then(|name| name.to_str())
            .map_or(self.relative.as_str(), |name| {
                name.split('.').next().unwrap_or(name)
            });
        match self.language {
            SchemaLanguage::SqlDdl => extract::ddl(text),
            SchemaLanguage::JsonSchema => extract::json_schema(text, stem),
            SchemaLanguage::Avro => extract::avro(text),
            SchemaLanguage::Protobuf => extract::protobuf(text),
            SchemaLanguage::GraphQl => extract::graphql(text),
            SchemaLanguage::Xsd => extract::xsd(text),
            SchemaLanguage::OpenApi => extract::openapi(text),
            SchemaLanguage::Dbt => extract::dbt(text),
            SchemaLanguage::Prisma => extract::prisma(text),
            SchemaLanguage::PythonOrm => extract::orm(text),
        }
    }
}

#[async_trait]
impl Collector for SchemaFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.source()?,
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (text, cut) = self.text().await?;
        let revision = format!(
            "data-schema-v1:{}:{}",
            self.relative,
            hex::encode(Sha256::digest(text.as_bytes()))
        );
        let mut schema = self
            .extract(&text)
            .with_context(|| format!("read schema {}", self.relative))?;
        schema.truncated |= cut;
        if schema.entities.is_empty() {
            return Ok(revision);
        }
        let node = Self::schema(&self.project, &self.relative);
        let mut facts: Vec<(NamedNode, NamedNode, Term)> = vec![
            // bounded: the schema's entity and field budgets.
            (
                node.clone(),
                rdf_type(),
                term("DataSchema").into(),
            ),
            (
                node.clone(),
                term("schemaPath"),
                Literal::new_simple_literal(&self.relative).into(),
            ),
            (
                node.clone(),
                term("schemaLanguage"),
                Literal::new_simple_literal(self.language.label()).into(),
            ),
            (
                node.clone(),
                term("modelingLevel"),
                self.language.level().iri().into(),
            ),
        ];
        if schema.truncated {
            facts.push((
                node.clone(),
                term("previewTruncated"),
                Literal::from(true).into(),
            ));
        }
        for (order, entity) in schema.entities.iter().enumerate() {
            let entity_node = identity("schema-entity", &[
                node.as_str(),
                &order.to_string(),
            ]);
            facts.push((
                node.clone(),
                term("schemaEntity"),
                entity_node.clone().into(),
            ));
            facts.push((
                entity_node.clone(),
                rdf_type(),
                term("SchemaEntity").into(),
            ));
            facts.push((
                entity_node.clone(),
                term("entityName"),
                Literal::new_simple_literal(&entity.name).into(),
            ));
            facts.push((
                entity_node.clone(),
                term("fieldOrder"),
                count(order),
            ));
            for (position, field) in entity.fields.iter().enumerate() {
                let field_node = identity("schema-field", &[
                    entity_node.as_str(),
                    &position.to_string(),
                ]);
                facts.push((
                    entity_node.clone(),
                    term("schemaField"),
                    field_node.clone().into(),
                ));
                facts.push((
                    field_node.clone(),
                    rdf_type(),
                    term("SchemaField").into(),
                ));
                facts.push((
                    field_node.clone(),
                    term("fieldName"),
                    Literal::new_simple_literal(field).into(),
                ));
                facts.push((field_node, term("fieldOrder"), count(position)));
            }
        }
        for (subject, predicate, object) in facts {
            stream
                .write(Quad::new(
                    subject,
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(revision)
    }
}

fn rdf_type() -> NamedNode { NamedNode::new_unchecked(RDF_TYPE) }

fn count(value: usize) -> Term {
    Literal::new_typed_literal(
        value.to_string(),
        NamedNode::new_unchecked(format!("{XSD}nonNegativeInteger")),
    )
    .into()
}
