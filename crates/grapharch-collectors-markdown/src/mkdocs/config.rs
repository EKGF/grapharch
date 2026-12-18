use {
    super::{extensions, warning::ImportWarning, yaml_tags::Untagged},
    anyhow::{Result, ensure},
    grapharch_core::yaml::{Mapping, Value},
    std::collections::BTreeSet,
};

pub(super) struct Config {
    pub title:         String,
    pub docs:          String,
    pub description:   Option<String>,
    pub repository:    Option<String>,
    pub site_url:      Option<String>,
    pub nav:           Option<Value>,
    pub warnings:      Vec<ImportWarning>,
    pub hints:         extensions::Hints,
    pub theme_name:    Option<String>,
    // bounded: the plugin entries of a 4096-node document.
    pub plugins:       Vec<String>,
    pub material:      super::material::Material,
    /// Whether a Markdown extension asks for typographic symbols.
    pub smart_symbols: bool,
}
impl Config {
    pub fn parse(body: &str) -> Result<Self> {
        ensure!(
            body.len() <= 128 * 1024,
            "MkDocs configuration exceeds 128 KiB"
        );
        reject_aliases(body)?;
        let Untagged { body, warnings: tag_warnings } = Untagged::read(body);
        let value: Value = grapharch_core::yaml::from_str(&body)?;
        if let Some(tag) = grapharch_core::yaml::first_local_tag(&body) {
            anyhow::bail!(
                "MkDocs YAML tag {tag} remained after tag reading; tags are \
                 not executed"
            );
        }
        let mut count = 0;
        safe(&value, 0, &mut count)?;
        let map = value.as_mapping().ok_or_else(|| {
            anyhow::anyhow!("MkDocs configuration must be a mapping")
        })?;
        let mut errors = Vec::new(); // bounded: YAML node limit 4096.
        let mut warnings = tag_warnings; // bounded: same node limit.
        let supported: BTreeSet<&str> = [
            "site_name",
            "site_description",
            "site_url",
            "site_author",
            "repo_url",
            "repo_name",
            "edit_uri",
            "copyright",
            "docs_dir",
            "site_dir",
            "nav",
            "theme",
            "plugins",
            "markdown_extensions",
            "strict",
            "dev_addr",
            "watch",
            "use_directory_urls",
            "validation",
            "extra",
            "extra_css",
            "extra_javascript",
            "hooks",
        ]
        .into_iter()
        .collect();
        for key in map.keys() {
            let key = key.as_str().ok_or_else(|| {
                anyhow::anyhow!("MkDocs option names must be strings")
            })?;
            if !supported.contains(key) {
                errors.push(format!(
                    "{key}: unsupported; remove it or supply explicit \
                     GraphArch configuration"
                ));
            }
        }
        for key in [
            "site_author",
            "repo_name",
            "edit_uri",
            "site_dir",
            "strict",
            "dev_addr",
            "watch",
            "validation",
        ] {
            if map.contains_key(key) {
                warnings.push(ImportWarning::substituted(format!(
                    "{key}: retained in the source configuration; GraphArch \
                     uses its own publication, validation, and output settings"
                )));
            }
        }
        if map
            .get("use_directory_urls")
            .is_some_and(|v| v != &Value::Bool(true))
        {
            errors.push(
                "use_directory_urls must be true; GraphArch uses directory \
                 routes"
                    .into(),
            );
        }
        warnings.extend(super::presentation::Presentation::read(map)?);
        let mut hints = extensions::Hints::default();
        extensions::read(
            map.get("markdown_extensions"),
            false,
            &mut errors,
            &mut warnings,
            &mut hints,
        )?;
        extensions::read(
            map.get("plugins"),
            true,
            &mut errors,
            &mut warnings,
            &mut hints,
        )?;
        if let Some(theme) = map.get("theme") {
            ensure!(
                theme.is_string() || theme.is_mapping(),
                "theme must be a name or option mapping"
            );
            let name = theme
                .as_str()
                .or_else(|| theme.get("name").and_then(Value::as_str))
                .unwrap_or("custom");
            warnings.push(ImportWarning::substituted(format!(
                "MkDocs theme {name:?} is presented with GraphArch's shared \
                 documentation theme; Python/Jinja/CSS is not imported"
            )));
            if let Some(theme) = theme.as_mapping() {
                for key in theme.keys() {
                    let key = key.as_str().ok_or_else(|| {
                        anyhow::anyhow!("theme keys must be strings")
                    })?;
                    if matches!(key, "custom_dir" | "static_templates") {
                        warnings.push(ImportWarning::not_executed(format!(
                            "theme.{key}: Jinja templates and partials are \
                             never rendered; content they add needs a native \
                             GraphArch documentor"
                        )));
                    } else if !matches!(key, "name" | "features" | "palette") {
                        warnings.push(ImportWarning::substituted(format!(
                            "theme.{key}: retained as source metadata; \
                             GraphArch controls this presentation setting"
                        )));
                    }
                }
            }
        }
        ensure!(
            errors.is_empty(),
            "Unsupported MkDocs configuration:\n{}",
            errors.join("\n")
        );
        let material = super::material::Material::read(map, &mut warnings)?;
        Ok(Self {
            theme_name: map.get("theme").and_then(|theme| {
                theme
                    .as_str()
                    .or_else(|| theme.get("name").and_then(Value::as_str))
                    .map(str::to_owned)
            }),
            plugins: names(map.get("plugins")),
            smart_symbols: names(map.get("markdown_extensions")).iter().any(
                |name| {
                    matches!(
                        name.as_str(),
                        "pymdownx.smartsymbols" | "mdx_emdash" | "smarty"
                    )
                },
            ),
            material,
            title: text(map, "site_name")?.ok_or_else(|| {
                anyhow::anyhow!("mkdocs.yml requires site_name")
            })?,
            docs: text(map, "docs_dir")?.unwrap_or_else(|| "docs".into()),
            description: text(map, "site_description")?,
            repository: text(map, "repo_url")?,
            site_url: text(map, "site_url")?,
            nav: map.get("nav").cloned(),
            warnings,
            hints,
        })
    }
}
/// The names of a plugin or extension list, whose entries are names or
/// one-entry option mappings.
fn names(list: Option<&Value>) -> Vec<String> {
    list.and_then(Value::as_sequence)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            entry.as_str().or_else(|| {
                entry
                    .as_mapping()
                    .and_then(|m| m.keys().next())
                    .and_then(Value::as_str)
            })
        })
        .map(str::to_owned)
        .collect()
}
fn text(map: &Mapping, key: &str) -> Result<Option<String>> {
    map.get(key)
        .map(|v| {
            let s = v
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("{key} must be text"))?;
            ensure!(
                !s.trim().is_empty() && s.len() <= 4096,
                "{key} must contain 1–4096 bytes"
            );
            Ok(s.to_owned())
        })
        .transpose()
}
fn safe(value: &Value, depth: usize, count: &mut usize) -> Result<()> {
    *count += 1;
    ensure!(
        *count <= 4096 && depth <= 16,
        "MkDocs YAML exceeds 4096 nodes or depth 16"
    );
    match value {
        Value::Sequence(values) => {
            for value in values {
                safe(value, depth + 1, count)?;
            }
        },
        Value::Mapping(values) => {
            for (key, value) in values {
                safe(key, depth + 1, count)?;
                safe(value, depth + 1, count)?;
            }
        },
        _ => {},
    }
    Ok(())
}
/// Anchors and aliases could expand past the node budget; tags are read as
/// data by [`Untagged`].
fn reject_aliases(body: &str) -> Result<()> { scan(body, &['&', '*']) }

pub(super) fn reject_tags(body: &str) -> Result<()> {
    scan(body, &['!', '&', '*'])
}

fn scan(body: &str, forbidden: &[char]) -> Result<()> {
    for line in body.lines() {
        let mut quote = None;
        let mut escaped = false;
        let mut boundary = true;
        for ch in line.chars() {
            if let Some(delimiter) = quote {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' && delimiter == '"' {
                    escaped = true;
                    continue;
                }
                if ch == delimiter {
                    quote = None;
                }
                continue;
            }
            if ch == '#' && boundary {
                break;
            }
            if ch == '\'' || ch == '"' {
                quote = Some(ch);
                continue;
            }
            ensure!(
                !(boundary && forbidden.contains(&ch)),
                "MkDocs YAML tags and aliases are not executed; replace \
                 Python tags, !ENV, anchors, and aliases with literal \
                 configuration values"
            );
            if !ch.is_whitespace() {
                boundary = matches!(ch, '[' | '{' | ',' | ':') ||
                    (boundary && ch == '-');
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
