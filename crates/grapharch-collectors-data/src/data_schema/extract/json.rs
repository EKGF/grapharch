//! JSON Schema documents and Avro schemas, read as JSON.
use {
    super::super::model::Schema,
    anyhow::{Context, Result, ensure},
    serde_json::{Map, Value},
};

/// Deepest nested record or definition followed.
const MAX_DEPTH: usize = 32;

fn keys(object: Option<&Value>) -> Vec<String> {
    object
        .and_then(Value::as_object)
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default()
}

/// The root schema, named by its `title` or `fallback`, and each entry of
/// `$defs` or `definitions`, with their `properties`.
pub(crate) fn json_schema(text: &str, fallback: &str) -> Result<Schema> {
    let root: Value =
        serde_json::from_str(text).context("JSON Schema is not valid JSON")?;
    let mut schema = Schema::default();
    let root = root
        .as_object()
        .context("a JSON Schema document must be an object")?;
    if root.contains_key("properties") {
        let name = root
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(fallback);
        schema.push(name, keys(root.get("properties")))?;
    }
    for section in ["$defs", "definitions"] {
        for (name, definition) in root
            .get(section)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            schema.push(name.as_str(), keys(definition.get("properties")))?;
        }
    }
    Ok(schema)
}

/// Every named record of an Avro schema, nested records included.
pub(crate) fn avro(text: &str) -> Result<Schema> {
    let root: Value =
        serde_json::from_str(text).context("Avro schema is not valid JSON")?;
    let mut schema = Schema::default();
    records(&root, &mut schema, 0)?;
    Ok(schema)
}

fn records(value: &Value, schema: &mut Schema, depth: usize) -> Result<()> {
    ensure!(
        depth <= MAX_DEPTH,
        "Avro schema nests more than {MAX_DEPTH} levels"
    );
    match value {
        Value::Array(union) => {
            for member in union {
                records(member, schema, depth + 1)?;
            }
        },
        Value::Object(object) => record(object, schema, depth)?,
        _ => {},
    }
    Ok(())
}

fn record(
    object: &Map<String, Value>,
    schema: &mut Schema,
    depth: usize,
) -> Result<()> {
    let fields = object.get("fields").and_then(Value::as_array);
    if object.get("type").and_then(Value::as_str) == Some("record") &&
        let Some(name) = object.get("name").and_then(Value::as_str)
    {
        let qualified = match object.get("namespace").and_then(Value::as_str) {
            Some(namespace) => format!("{namespace}.{name}"),
            None => name.to_owned(),
        };
        let names = fields.into_iter().flatten().filter_map(|field| {
            field.get("name").and_then(Value::as_str).map(str::to_owned)
        });
        schema.push(qualified, names.collect::<Vec<_>>())?;
    }
    for nested in fields
        .into_iter()
        .flatten()
        .filter_map(|field| field.get("type"))
    {
        records(nested, schema, depth + 1)?;
    }
    for key in ["items", "values"] {
        if let Some(nested) = object.get(key) {
            records(nested, schema, depth + 1)?;
        }
    }
    if let Some(nested @ (Value::Object(_) | Value::Array(_))) =
        object.get("type")
    {
        records(nested, schema, depth + 1)?;
    }
    Ok(())
}
