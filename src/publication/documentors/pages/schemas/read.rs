//! The collected data schemas.
use {
    crate::publication::core::{namespace::term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most schema files one website documents.
const MAX_SCHEMAS: usize = 1024;

pub(super) struct Entity {
    order:             u64,
    pub(super) name:   String,
    // bounded: the collector's field budget.
    pub(super) fields: Vec<(u64, String)>,
}

pub(super) struct DataSchema {
    pub(super) iri:       NamedNode,
    pub(super) path:      String,
    pub(super) language:  String,
    pub(super) level:     String,
    pub(super) truncated: bool,
    // bounded: the collector's entity budget.
    pub(super) entities:  Vec<Entity>,
}

/// Every schema, by repository path.
pub(super) struct Schemas {
    // bounded: MAX_SCHEMAS.
    pub(super) schemas: BTreeMap<String, DataSchema>,
}

impl Schemas {
    pub(super) async fn read(view: &RevisionView) -> Result<Self> {
        let p = |pattern: &str, index| view.pattern(pattern, index);
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?s ?path ?language ?level ?truncated WHERE {{ {} {} \
                 {} {} OPTIONAL {{ {} }} }}",
                p(&format!("?s a {}", term("DataSchema")), 0),
                p(&format!("?s {} ?path", term("schemaPath")), 1),
                p(
                    &format!("?s {} ?language", term("schemaLanguage")),
                    2
                ),
                p(&format!("?s {} ?level", term("modelingLevel")), 3),
                p(
                    &format!("?s {} ?truncated", term("previewTruncated")),
                    4
                ),
            ))
            .await?;
        let mut schemas: BTreeMap<String, DataSchema> = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            let path = text(&row["path"])?;
            ensure!(
                !schemas.contains_key(&path),
                "schema {path} has more than one language or level"
            );
            ensure!(
                schemas.len() < MAX_SCHEMAS,
                "the repository has more than {MAX_SCHEMAS} schema files"
            );
            schemas.insert(path.clone(), DataSchema {
                iri: named(&row["s"])?,
                path,
                language: text(&row["language"])?,
                level: level(&named(&row["level"])?)?.to_owned(),
                truncated: row.get("truncated").is_some_and(
                    |t| matches!(t, Term::Literal(l) if l.value() == "true"),
                ),
                entities: Vec::new(),
            });
        }
        let mut catalog = Self { schemas };
        catalog.read_entities(view).await?;
        Ok(catalog)
    }

    async fn read_entities(&mut self, view: &RevisionView) -> Result<()> {
        let p = |pattern: &str, index| view.pattern(pattern, index);
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?s ?entity ?name ?order ?field ?position WHERE {{ {} \
                 {} {} OPTIONAL {{ {} {} {} }} }} ORDER BY ?s ?entity",
                p(&format!("?s {} ?entity", term("schemaEntity")), 0),
                p(
                    &format!("?entity {} ?name", term("entityName")),
                    1
                ),
                p(
                    &format!("?entity {} ?order", term("fieldOrder")),
                    2
                ),
                p(
                    &format!("?entity {} ?node", term("schemaField")),
                    3
                ),
                p(&format!("?node {} ?field", term("fieldName")), 4),
                p(
                    &format!("?node {} ?position", term("fieldOrder")),
                    5
                ),
            ))
            .await?;
        // bounded: one entry per schema.
        let paths: BTreeMap<NamedNode, String> = self
            .schemas
            .iter()
            .map(|(path, schema)| (schema.iri.clone(), path.clone()))
            .collect();
        let mut current: Option<NamedNode> = None;
        while let Some(row) = rows.next().await? {
            let iri = named(&row["s"])?;
            let Some(schema) =
                paths.get(&iri).and_then(|path| self.schemas.get_mut(path))
            else {
                bail!("entity of {iri} belongs to no schema")
            };
            let entity = named(&row["entity"])?;
            if current.as_ref() != Some(&entity) {
                schema.entities.push(Entity {
                    order:  number(&row["order"])?,
                    name:   text(&row["name"])?,
                    fields: Vec::new(),
                });
                current = Some(entity);
            }
            if let Some(field) = row.get("field") {
                let last =
                    schema.entities.last_mut().expect("entity pushed above");
                last.fields.push((number(&row["position"])?, text(field)?));
            }
        }
        for schema in self.schemas.values_mut() {
            schema.entities.sort_by_key(|entity| entity.order);
            for entity in &mut schema.entities {
                entity.fields.sort_by_key(|(position, _)| *position);
            }
        }
        Ok(())
    }
}

/// The reader-facing name of a `ga:ModelingLevel`.
fn level(iri: &NamedNode) -> Result<&'static str> {
    for (local, label) in [
        ("ConceptualLevel", "Conceptual"),
        ("LogicalLevel", "Logical"),
        ("PhysicalLevel", "Physical"),
        ("UnknownLevel", "Unknown"),
    ] {
        if *iri == term(local) {
            return Ok(label);
        }
    }
    bail!("{iri} is not a modelling level")
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("schema facts must name IRIs, not {other}"),
    }
}

fn text(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal) => Ok(literal.value().to_owned()),
        other => bail!("schema facts must be literals, not {other}"),
    }
}

fn number(term: &Term) -> Result<u64> { Ok(text(term)?.parse()?) }
