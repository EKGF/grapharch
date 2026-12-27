use {
    super::{lit, q, title},
    crate::import_refinement::{ImportRefinement, ImportStream},
    anyhow::{Result, ensure},
    grapharch_core::{dataset::identity, namespace::term},
    grapharch_yaml::{Mapping, Value},
    oxrdf::NamedNode,
    std::path::{Component, Path},
};

/// `nav` without the pages beneath `root` that a hint leaves out, and without
/// the sections that become empty; nothing when no entry remains.
pub(super) fn without_excluded(
    nav: Value,
    root: &Path,
    refinement: &ImportRefinement,
) -> Option<Value> {
    match nav {
        Value::Sequence(items) if !items.is_empty() => {
            // bounded: the YAML node limit.
            let kept: Vec<Value> = items
                .into_iter()
                .filter_map(|item| without_excluded(item, root, refinement))
                .collect();
            (!kept.is_empty()).then_some(Value::Sequence(kept))
        },
        Value::Mapping(entry) if entry.len() == 1 => {
            let (label, value) = entry.iter().next()?;
            let mut kept = Mapping::new();
            kept.insert(
                label.clone(),
                without_excluded(value.clone(), root, refinement)?,
            );
            Some(Value::Mapping(kept))
        },
        Value::String(path) => {
            let file =
                path.split_once('#').map_or(path.as_str(), |(file, _)| file);
            (!refinement.excludes(&root.join(file)))
                .then_some(Value::String(path))
        },
        // Anything else is no navigation, which `write` reports.
        other => Some(other),
    }
}

pub(super) async fn write(
    stream: &mut ImportStream<'_>,
    profile: &NamedNode,
    root: &Path,
    nav: &Value,
) -> Result<()> {
    let sidebar = identity("mkdocs-navigation", &[
        profile.as_str(),
        "sidebar",
    ]);
    let primary = identity("mkdocs-navigation", &[
        profile.as_str(),
        "primary",
    ]);
    for (tree, region) in [(&sidebar, "sidebar"), (&primary, "primary")] {
        for quad in [
            q(profile, "navigation", tree.clone()),
            q(tree, "type", term("Navigation")),
            q(tree, "navigationRegion", lit(region)),
            title(tree, "Documentation"),
        ] {
            stream.write(quad).await?;
        }
    }
    let mut pending = vec![(nav, None::<NamedNode>, String::new(), 0usize)]; // bounded: 512 entries, depth 16 validated in YAML.
    let mut count = 0;
    while let Some((items, parent, prefix, depth)) = pending.pop() {
        ensure!(depth <= 16, "MkDocs navigation exceeds depth 16");
        let items = items.as_sequence().ok_or_else(|| {
            anyhow::anyhow!("MkDocs nav sections must be lists")
        })?;
        ensure!(
            !items.is_empty(),
            "MkDocs nav sections cannot be empty"
        );
        for (order, item) in items.iter().enumerate() {
            count += 1;
            ensure!(
                count <= 512,
                "MkDocs navigation exceeds 512 entries"
            );
            let (label, value) = if let Some(map) = item.as_mapping() {
                ensure!(map.len() == 1, "nav entry must have one label");
                let (key, value) = map.iter().next().unwrap();
                (
                    Some(key.as_str().ok_or_else(|| {
                        anyhow::anyhow!("nav label must be text")
                    })?),
                    value,
                )
            } else {
                (None, item)
            };
            let position = format!("{prefix}/{order}");
            let entry = identity("mkdocs-navigation-entry", &[
                profile.as_str(),
                &position,
            ]);
            for quad in [
                q(&sidebar, "navigationEntry", entry.clone()),
                q(&primary, "navigationEntry", entry.clone()),
                q(&entry, "type", term("NavigationEntry")),
                q(
                    &entry,
                    "order",
                    oxrdf::Literal::from(order as u32),
                ),
            ] {
                stream.write(quad).await?;
            }
            if let Some(parent) = &parent {
                stream
                    .write(q(&entry, "parentEntry", parent.clone()))
                    .await?;
            }
            if let Some(label) = label {
                ensure!(!label.is_empty(), "nav labels cannot be empty");
                stream.write(title(&entry, label)).await?;
            }
            if value.is_sequence() {
                ensure!(label.is_some(), "nav section needs a label");
                pending.push((value, Some(entry), position, depth + 1));
                continue;
            }
            let path = value.as_str().ok_or_else(|| {
                anyhow::anyhow!("nav destination must be a path or URL")
            })?;
            if let Ok(url) = url::Url::parse(path) {
                ensure!(
                    matches!(url.scheme(), "https" | "http" | "mailto"),
                    "unsafe nav URL"
                );
                stream.write(q(&entry, "url", lit(path))).await?;
                if label.is_none() {
                    stream.write(title(&entry, path)).await?;
                }
                continue;
            }
            let (path, anchor) = path
                .split_once('#')
                .map_or((path, None), |(p, a)| (p, Some(a)));
            ensure!(
                !path.is_empty() &&
                    !path.contains('?') &&
                    !Path::new(path)
                        .components()
                        .any(|c| !matches!(c, Component::Normal(_))),
                "nav path must be relative to docs_dir: {path}"
            );
            let file = root.join(path);
            let canonical =
                async_fs_io::canonicalize(&file).await.map_err(|error| {
                    anyhow::anyhow!("nav destination {path}: {error}")
                })?;
            ensure!(
                canonical.starts_with(root) &&
                    canonical.is_file() &&
                    grapharch_core::page::PageFormat::of(&canonical)
                        .is_some(),
                "nav destination must be a contained Markdown file: {path}"
            );
            stream.write(q(&entry, "sourcePath", lit(path))).await?;
            if let Some(anchor) = anchor {
                ensure!(!anchor.is_empty(), "nav anchor cannot be empty");
                stream
                    .write(q(&entry, "headingAnchor", lit(anchor)))
                    .await?;
            }
        }
    }
    Ok(())
}
