//! OpenAPI operations and their unmodified contract evidence, with no remote
//! fetches.
use {
    super::model::{Api, Operation, SourceBudget, method},
    anyhow::{Context, Result, ensure},
    grapharch_core::yaml::{Mapping, Value},
};
fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> { value.get(key) }
fn text(value: &Value, key: &str) -> String {
    get(value, key).and_then(Value::as_str).unwrap_or("").into()
}
fn resolve<'a>(root: &'a Value, value: &'a Value) -> Result<&'a Value> {
    let mut current = value;
    let mut seen = std::collections::BTreeSet::new(); // bounded: 32 reference hops.
    for _ in 0..32 {
        let Some(reference) = get(current, "$ref").and_then(Value::as_str)
        else {
            return Ok(current)
        };
        ensure!(
            reference.starts_with("#/"),
            "external OpenAPI reference is unresolved: {reference}"
        );
        ensure!(
            seen.insert(reference),
            "cyclic OpenAPI reference {reference}"
        );
        current = root;
        for key in reference[2..].split('/') {
            let key = key.replace("~1", "/").replace("~0", "~");
            current = get(current, &key).with_context(|| {
                format!("unresolved OpenAPI reference {reference}")
            })?;
        }
    }
    anyhow::bail!("OpenAPI reference depth exceeds 32")
}
pub(super) fn parse(source: &str) -> Result<Vec<Api>> {
    let root: Value = grapharch_core::yaml::from_str(source)
        .context("invalid OpenAPI JSON/YAML")?;
    let version = text(&root, "openapi");
    ensure!(
        version.starts_with("3.0.") ||
            version.starts_with("3.1.") ||
            text(&root, "swagger") == "2.0",
        "unsupported or missing OpenAPI version"
    );
    let mut api = Api::new("openapi", "OpenAPI");
    if let Some(info) = get(&root, "info") {
        api.name = text(info, "title");
    }
    if api.name.is_empty() {
        api.name = "OpenAPI specification".into();
        api.findings.note("This specification states no info.title");
    }
    let mut metadata = root
        .as_mapping()
        .context("OpenAPI document must be an object")?
        .clone();
    metadata.remove("paths");
    if get(&root, "webhooks").is_some() {
        api.findings.omitted(
            "OpenAPI webhook definitions are retained as contract evidence; \
             only paths operations receive operation pages.",
        );
    }
    api.detail = grapharch_core::yaml::to_string(&metadata)?;
    if let Some(paths) = get(&root, "paths") {
        let paths = paths
            .as_mapping()
            .context("OpenAPI paths must be an object")?;
        let mut budget = SourceBudget::new();
        for (path, entry) in paths {
            let path =
                path.as_str().context("OpenAPI path must be a string")?;
            if path.starts_with("x-") {
                continue
            }
            // A path or operation that cannot be read costs only itself.
            let entry = match path_item(&root, entry) {
                Ok(entry) => entry,
                Err(error) => {
                    api.findings.omitted(format!("{path}: {error:#}"));
                    continue
                },
            };
            for (verb, operation) in entry {
                let Some(verb) = verb.as_str().filter(|verb| method(verb))
                else {
                    continue
                };
                match read(&root, entry, path, verb, operation) {
                    Ok(operation) => api.push(operation, &mut budget),
                    Err(error) => {
                        api.findings.omitted(format!(
                            "{} {path}: {error:#}",
                            verb.to_ascii_uppercase()
                        ))
                    },
                }
            }
        }
    }
    Ok(vec![api])
}

fn path_item<'a>(root: &'a Value, entry: &'a Value) -> Result<&'a Mapping> {
    resolve(root, entry)?
        .as_mapping()
        .context("OpenAPI path item must be an object")
}

/// One operation with what it inherits from its path and the specification.
fn read(
    root: &Value,
    entry: &Mapping,
    path: &str,
    verb: &str,
    operation: &Value,
) -> Result<Operation> {
    let mut contract = operation
        .as_mapping()
        .context("OpenAPI operation must be an object")?
        .clone();
    // Operation parameters override path parameters with the same
    // name/location.
    let mut parameters = std::collections::BTreeMap::new(); // bounded: one capped OpenAPI document.
    for list in [entry.get("parameters"), get(operation, "parameters")]
        .into_iter()
        .flatten()
    {
        for param in list
            .as_sequence()
            .context("OpenAPI parameters must be an array")?
        {
            let param = resolve(root, param)?;
            let name = text(param, "name");
            let location = text(param, "in");
            ensure!(
                !name.is_empty() && !location.is_empty(),
                "OpenAPI parameter requires name and in"
            );
            parameters.insert((name, location), param.clone());
        }
    }
    if !parameters.is_empty() {
        contract.insert(
            "parameters",
            Value::Sequence(parameters.into_values().collect()),
        );
    }
    if !contract.contains_key("security") &&
        let Some(security) = get(root, "security")
    {
        contract.insert("security", security.clone());
    }
    for key in ["servers", "consumes", "produces"] {
        if !contract.contains_key(key) &&
            let Some(value) = entry.get(key).or_else(|| get(root, key))
        {
            contract.insert(key, value.clone());
        }
    }
    Ok(Operation {
        method: verb.into(),
        path: path.into(),
        summary: text(operation, "summary"),
        detail: grapharch_core::yaml::to_string(&contract)?,
        ..Operation::default()
    })
}
