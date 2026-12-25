//! Writing the Schemas pages as one generated contribution.
use {
    super::read::{DataSchema, Schemas},
    crate::datasets::route,
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::{Dataset, Stage, identity},
        documentor::Documentor,
        namespace::{RDF_TYPE, term},
        plain_text::PlainText,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::fmt::Write,
};

const PROCESSOR: &str = "urn:grapharch:schemas-documentor";
const INDEX_ROUTE: &str = "data/schemas/";

fn cell(text: &str) -> String { PlainText::new(text).cell() }

fn code(text: &str) -> String {
    format!("`{}`", text.replace(['`', '|', '\n', '\r'], " "))
}

fn index(schemas: &Schemas) -> Result<String> {
    let mut body = String::from(
        "Schemas found by reading each file's text; none of them is \
         executed.\n\n| File | Language | Level | Entities |\n| --- | --- | \
         --- | ---: |\n",
    );
    for schema in schemas.schemas.values() {
        writeln!(
            body,
            "| [{}]({}index.md) | {} | {} | {} |",
            cell(&schema.path),
            &route::under(INDEX_ROUTE, &schema.path)?[INDEX_ROUTE.len()..],
            cell(&schema.language),
            cell(&schema.level),
            schema.entities.len()
        )?;
    }
    Ok(body)
}

fn detail(schema: &DataSchema) -> Result<String> {
    let route = route::under(INDEX_ROUTE, &schema.path)?;
    let up = "../".repeat(route[INDEX_ROUTE.len()..].matches('/').count());
    let mut body = format!(
        "[Schemas]({up}index.md)\n\n- Path {}\n- Language {}\n- Modelling \
         level {}\n",
        code(&schema.path),
        cell(&schema.language),
        cell(&schema.level)
    );
    for entity in &schema.entities {
        writeln!(body, "\n## {}\n", cell(&entity.name))?;
        if entity.fields.is_empty() {
            body.push_str("No fields are declared.\n");
        }
        for (_, field) in &entity.fields {
            writeln!(body, "- {}", code(field))?;
        }
    }
    if schema.truncated {
        body.push_str(
            "\nThe schema exceeds its budget; further entities or fields \
             exist.\n",
        );
    }
    Ok(body)
}

/// Document every collected schema, or nothing when there is none.
pub struct SchemaPagesDocumentor<'a> {
    dataset: &'a Dataset,
    pages:   &'a dyn GeneratedMarkdown,
    project: &'a str,
}

impl<'a> SchemaPagesDocumentor<'a> {
    /// Document `project` from what `dataset` holds, writing pages with
    /// `pages`.
    pub fn new(
        dataset: &'a Dataset,
        pages: &'a dyn GeneratedMarkdown,
        project: &'a str,
    ) -> Self {
        Self { dataset, pages, project }
    }
}

#[async_trait]
impl Documentor for SchemaPagesDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project } = *self;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project).await?,
        );
        let schemas = Schemas::read(&view).await?;
        let labels = crate::file_labels::FileLabels::read(
            &view,
            schemas.schemas.keys().map(String::as_str),
        )
        .await?;
        let mut bodies = Vec::new(); // bounded: one body per schema and the index.
        if !schemas.schemas.is_empty() {
            bodies.push(index(&schemas)?);
            for schema in schemas.schemas.values() {
                bodies.push(detail(schema)?);
            }
        }
        let mut hash = Sha256::new();
        for body in &bodies {
            hash.update((body.len() as u64).to_le_bytes());
            hash.update(body.as_bytes());
        }
        let revision = format!("schemas-v1:{}", hex::encode(hash.finalize()));
        let mut stream = writer
            .begin_stage(
                project,
                PROCESSOR,
                project,
                &revision,
                Stage::Document,
            )
            .await?;
        if let Err(error) = write(
            &mut stream,
            &SectionPages { markdown: pages, project, revision: &revision },
            &schemas,
            &labels,
            bodies,
        )
        .await
        {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

async fn write(
    stream: &mut ContributionStream,
    pages: &SectionPages<'_>,
    schemas: &Schemas,
    labels: &crate::file_labels::FileLabels,
    bodies: Vec<String>,
) -> Result<()> {
    let project = pages.project;
    let mut bodies = bodies.into_iter();
    let Some(index_body) = bodies.next() else {
        return Ok(())
    };
    let index = identity("schemas-index", &[project]);
    pages
        .write(stream, &index, "Schemas", INDEX_ROUTE, index_body)
        .await?;
    fact(
        stream,
        &index,
        NamedNode::new_unchecked(RDF_TYPE),
        term("SectionIndexPage").into(),
    )
    .await?;
    for (schema, body) in schemas.schemas.values().zip(bodies) {
        let id = identity("schema-page", &[project, schema.iri.as_str()]);
        let title = labels.label(&schema.path);
        pages
            .write(
                stream,
                &id,
                title,
                &route::under(INDEX_ROUTE, &schema.path)?,
                body,
            )
            .await?;
        fact(
            stream,
            &id,
            term("navigationHint"),
            oxrdf::Literal::new_simple_literal(&schema.path).into(),
        )
        .await?;
        fact(
            stream,
            &id,
            NamedNode::new_unchecked(RDF_TYPE),
            term("SchemaPage").into(),
        )
        .await?;
        fact(
            stream,
            &id,
            term("parentTopic"),
            index.clone().into(),
        )
        .await?;
        fact(
            stream,
            &id,
            NamedNode::new_unchecked("http://purl.org/dc/terms/subject"),
            schema.iri.clone().into(),
        )
        .await?;
    }
    Ok(())
}

/// Generated Markdown pages of this section's one contribution.
struct SectionPages<'a> {
    markdown: &'a dyn GeneratedMarkdown,
    project:  &'a str,
    revision: &'a str,
}

impl SectionPages<'_> {
    async fn write(
        &self,
        stream: &mut ContributionStream,
        id: &NamedNode,
        title: &str,
        route: &str,
        body: String,
    ) -> Result<()> {
        self.markdown
            .page(self.project, PROCESSOR, GeneratedPage {
                source: id.as_str(),
                id,
                path: &format!("{route}index.md"),
                title,
                route,
                body,
                revision: self.revision.to_owned(),
            })?
            .produce(stream)
            .await?;
        fact(
            stream,
            id,
            term("section"),
            term("SchemasSection").into(),
        )
        .await
    }
}

async fn fact(
    stream: &mut ContributionStream,
    subject: &NamedNode,
    predicate: NamedNode,
    object: Term,
) -> Result<()> {
    stream
        .write(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ))
        .await
}
