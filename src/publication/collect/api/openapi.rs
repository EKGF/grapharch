//! OpenAPI operations and their unmodified contract evidence, with no remote
//! fetches.
use {
    super::model::{Api, Operation, method},
    anyhow::{Context, Result, ensure},
    serde_yaml::{Mapping, Value},
};
fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_mapping()?.get(Value::from(key))
}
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
    let root: Value =
        serde_yaml::from_str(source).context("invalid OpenAPI JSON/YAML")?;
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
    ensure!(
        !api.name.is_empty(),
        "OpenAPI info.title is required"
    );
    let mut metadata = Mapping::new();
    for key in [
        "info",
        "definitions",
        "consumes",
        "produces",
        "servers",
        "host",
        "basePath",
        "schemes",
        "security",
        "components",
        "securityDefinitions",
    ] {
        if let Some(value) = get(&root, key) {
            metadata.insert(Value::from(key), value.clone());
        }
    }
    api.detail = serde_yaml::to_string(&metadata)?;
    if let Some(paths) = get(&root, "paths") {
        let paths = paths
            .as_mapping()
            .context("OpenAPI paths must be an object")?;
        for (path, entry) in paths {
            let path =
                path.as_str().context("OpenAPI path must be a string")?;
            if path.starts_with("x-") {
                continue
            }
            let entry = resolve(&root, entry)?;
            for (verb, operation) in entry
                .as_mapping()
                .context("OpenAPI path item must be an object")?
            {
                let verb =
                    verb.as_str().context("OpenAPI method must be a string")?;
                if !method(verb) {
                    continue
                }
                let mut contract = operation
                    .as_mapping()
                    .context("OpenAPI operation must be an object")?
                    .clone();
                // Operation parameters override path parameters with the same
                // name/location.
                let mut parameters = std::collections::BTreeMap::new(); // bounded: one capped OpenAPI document.
                for owner in [entry, operation] {
                    if let Some(list) = get(owner, "parameters") {
                        for param in list
                            .as_sequence()
                            .context("OpenAPI parameters must be an array")?
                        {
                            let param = resolve(&root, param)?;
                            let name = text(param, "name");
                            let location = text(param, "in");
                            ensure!(
                                !name.is_empty() && !location.is_empty(),
                                "OpenAPI parameter requires name and in"
                            );
                            parameters.insert((name, location), param.clone());
                        }
                    }
                }
                if !parameters.is_empty() {
                    contract.insert(
                        Value::from("parameters"),
                        Value::Sequence(parameters.into_values().collect()),
                    );
                }
                if !contract.contains_key(Value::from("security")) &&
                    let Some(security) = get(&root, "security")
                {
                    contract.insert(Value::from("security"), security.clone());
                }
                for key in ["servers", "consumes", "produces"] {
                    if !contract.contains_key(Value::from(key)) &&
                        let Some(value) =
                            get(entry, key).or_else(|| get(&root, key))
                    {
                        contract.insert(Value::from(key), value.clone());
                    }
                }
                let summary = text(operation, "summary");
                api.push(Operation {
                    method: verb.into(),
                    path: path.into(),
                    summary,
                    detail: serde_yaml::to_string(&contract)?,
                    ..Operation::default()
                })?;
            }
        }
    }
    Ok(vec![api])
}
