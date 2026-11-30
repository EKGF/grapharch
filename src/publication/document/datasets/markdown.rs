//! The index and distribution page bodies.
use {
    super::{
        catalog::{Catalog, Distribution},
        route::INDEX_ROUTE,
    },
    crate::publication::{
        document::plain_text::PlainText,
        source_link::SourceLinks,
    },
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::{collections::BTreeMap, fmt::Write},
};

/// Namespace IRIs to their declared prefixes.
pub(super) type Prefixes = BTreeMap<String, String>;

/// The shortest prefixed name of `iri`, or the IRI itself.
fn compact(prefixes: &Prefixes, iri: &NamedNode) -> String {
    prefixes
        .iter()
        .filter_map(|(namespace, prefix)| {
            iri.as_str()
                .strip_prefix(namespace.as_str())
                .map(|local| (namespace.len(), prefix, local))
        })
        .max_by_key(|(length, _, _)| *length)
        .map_or_else(
            || iri.as_str().to_owned(),
            |(_, prefix, local)| format!("{prefix}:{local}"),
        )
}

fn cell(text: &str) -> String { PlainText::new(text).cell() }

fn code(text: &str) -> String {
    let fence = "`"
        .repeat(text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
    format!(
        "{fence} {} {fence}",
        text.replace(['\r', '\n', '|'], " ")
    )
}

/// A byte count as readers compare sizes.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn date(modified: Option<&Term>) -> String {
    match modified {
        Some(Term::Literal(value)) => {
            value.value().get(..10).unwrap_or(value.value()).to_owned()
        },
        _ => "—".into(),
    }
}

/// What the preview shows in one line of the index.
fn summary(distribution: &Distribution) -> String {
    if let Some(statements) = distribution.statements {
        return format!(
            "{statements} statements, {} classes, {} predicates",
            distribution.classes.len(),
            distribution.predicates.len()
        );
    }
    if !distribution.fields.is_empty() {
        let columns = format!("{} fields", distribution.fields.len());
        return match distribution.rows {
            Some(rows) => format!("{columns}, {rows} rows"),
            None => columns,
        };
    }
    "—".into()
}

pub(super) fn index(catalog: &Catalog) -> Result<String> {
    let mut body = String::from(
        "The repository is one DCAT catalogue and dataset; each data file is \
         one distribution.\n\n| File | Format | Size | Modified | Preview \
         |\n| --- | --- | ---: | --- | --- |\n",
    );
    for distribution in catalog.distributions.values() {
        writeln!(
            body,
            "| [{}]({}index.md) | {} | {} | {} | {} |",
            cell(&distribution.path),
            &distribution.route[INDEX_ROUTE.len()..],
            cell(&distribution.format),
            size(distribution.bytes),
            date(distribution.modified.as_ref()),
            cell(&summary(distribution)),
        )?;
    }
    Ok(body)
}

pub(super) fn detail(
    distribution: &Distribution,
    links: Option<&SourceLinks>,
    prefixes: &Prefixes,
) -> Result<String> {
    let up = "../"
        .repeat(distribution.route[INDEX_ROUTE.len()..].matches('/').count());
    let mut body = format!("[Datasets]({up}index.md)\n\n## Distribution\n\n");
    writeln!(body, "- Path {}", code(&distribution.path))?;
    writeln!(
        body,
        "- Format {} · {}",
        cell(&distribution.format),
        code(distribution.media_type.as_str())
    )?;
    writeln!(
        body,
        "- Size {} ({} bytes)",
        size(distribution.bytes),
        distribution.bytes
    )?;
    writeln!(
        body,
        "- Modified {}",
        date(distribution.modified.as_ref())
    )?;
    if let Some(rows) = distribution.rows {
        writeln!(body, "- Rows {rows}, as the file declares")?;
    }
    if let Some(links) = links {
        writeln!(
            body,
            "- [Download]({})",
            links.href("", &distribution.path)?
        )?;
    }
    if !distribution.fields.is_empty() {
        body.push_str(
            "\n## Schema preview\n\n| # | Field | Type |\n| ---: | --- | --- \
             |\n",
        );
        for (order, field) in distribution.fields.iter().enumerate() {
            writeln!(
                body,
                "| {} | {} | {} |",
                order + 1,
                code(&field.name),
                field.kind.as_deref().map_or_else(|| "—".to_owned(), code)
            )?;
        }
    }
    if let Some(statements) = distribution.statements {
        writeln!(
            body,
            "\n## RDF content\n\n{statements} statements."
        )?;
        usages(
            &mut body,
            prefixes,
            "Classes",
            "Instances",
            &distribution.classes,
        )?;
        usages(
            &mut body,
            prefixes,
            "Predicates",
            "Statements",
            &distribution.predicates,
        )?;
    }
    if distribution.truncated {
        body.push_str(
            "\nThe preview stops at its budget; the file has further fields \
             or terms.\n",
        );
    }
    Ok(body)
}

fn usages(
    body: &mut String,
    prefixes: &Prefixes,
    title: &str,
    column: &str,
    usages: &[(NamedNode, u64)],
) -> Result<()> {
    if usages.is_empty() {
        return Ok(());
    }
    write!(
        body,
        "\n### {title}\n\n| Term | {column} |\n| --- | ---: |\n"
    )?;
    for (term, count) in usages {
        writeln!(
            body,
            "| {} | {count} |",
            code(&compact(prefixes, term))
        )?;
    }
    Ok(())
}
