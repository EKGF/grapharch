//! OpenAPI component schemas and dbt model properties, read as YAML (a
//! superset of the JSON that OpenAPI also uses).
use {
    super::super::model::Schema,
    anyhow::{Context, Result},
    grapharch_core::yaml::{Mapping, Value},
};

fn text_keys(mapping: Option<&Value>) -> Vec<String> {
    mapping
        .and_then(Value::as_mapping)
        .map(|map| {
            map.keys()
                .filter_map(|key| key.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn get<'a>(mapping: &'a Mapping, key: &str) -> Option<&'a Value> {
    mapping.get(key)
}

/// `components.schemas` (OpenAPI 3) or `definitions` (Swagger 2), with
/// their properties; nothing for a document that is neither.
pub(crate) fn openapi(text: &str) -> Result<Schema> {
    let root: Value = grapharch_core::yaml::from_str(text)
        .context("OpenAPI document is not valid YAML or JSON")?;
    let mut schema = Schema::default();
    let Some(root) = root.as_mapping() else {
        return Ok(schema)
    };
    if get(root, "openapi").is_none() && get(root, "swagger").is_none() {
        return Ok(schema);
    }
    let schemas = get(root, "components")
        .and_then(Value::as_mapping)
        .and_then(|components| get(components, "schemas"))
        .or_else(|| get(root, "definitions"));
    for (name, definition) in
        schemas.and_then(Value::as_mapping).into_iter().flatten()
    {
        let Some(name) = name.as_str() else { continue };
        let properties = definition
            .as_mapping()
            .and_then(|definition| get(definition, "properties"));
        schema.push(name, text_keys(properties))?;
    }
    Ok(schema)
}

/// The `models` of a dbt properties file, with their documented columns.
pub(crate) fn dbt(text: &str) -> Result<Schema> {
    let root: Value = grapharch_core::yaml::from_str(text)
        .context("dbt properties file is not valid YAML")?;
    let mut schema = Schema::default();
    let models = root
        .as_mapping()
        .and_then(|root| get(root, "models"))
        .and_then(Value::as_sequence);
    for model in models.into_iter().flatten().filter_map(Value::as_mapping) {
        let Some(name) = get(model, "name").and_then(Value::as_str) else {
            continue
        };
        let columns = get(model, "columns")
            .and_then(Value::as_sequence)
            .into_iter()
            .flatten()
            .filter_map(|column| {
                column
                    .as_mapping()
                    .and_then(|c| get(c, "name"))
                    .and_then(Value::as_str)
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        schema.push(name, columns)?;
    }
    Ok(schema)
}
