//! The index and distribution page bodies.
use {
    super::{
        catalog::{Catalog, Distribution},
        route::INDEX_ROUTE,
        use_cases::UseCaseDataset,
    },
    anyhow::Result,
    grapharch_core::{
        MAX_RDF_BYTES,
        plain_text::PlainText,
        source_link::SourceLinks,
    },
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

pub(super) fn cell(text: &str) -> String { PlainText::new(text).cell() }

fn code(text: &str) -> String {
    let fence = "`"
        .repeat(text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
    format!(
        "{fence} {} {fence}",
        text.replace(['\r', '\n', '|'], " ")
    )
}

/// A byte count as readers compare sizes.
pub(super) fn size(bytes: u64) -> String {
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

/// The index body; each row links the file's home page, at the relative
/// source path that `targets` gives by repository path. A file without a
/// distribution, as `undistributed` lists with its page's relative source
/// path, is a row without a preview.
pub(super) fn index(
    catalog: &Catalog,
    targets: &BTreeMap<String, String>,
    undistributed: &[(String, String)],
    use_cases: Option<&UseCaseDataset>,
) -> Result<String> {
    let mut body = String::from(
        "The repository is one DCAT catalogue and dataset; each data file is \
         one distribution.\n\n| File | Format | Size | Modified | Preview \
         |\n| --- | --- | ---: | --- | --- |\n",
    );
    if let Some(use_cases) = use_cases {
        body.push_str(&use_cases.row());
    }
    for distribution in catalog.distributions.values() {
        writeln!(
            body,
            "| [{}]({}) | {} | {} | {} | {} |",
            cell(&distribution.path),
            targets[&distribution.path],
            cell(&distribution.format),
            size(distribution.bytes),
            date(distribution.modified.as_ref()),
            cell(&summary(distribution)),
        )?;
    }
    for (path, target) in undistributed {
        writeln!(
            body,
            "| [{}]({target}) | — | — | — | — |",
            cell(path)
        )?;
    }
    Ok(body)
}

/// The distribution's metadata: the body of its own page, or, when the file
/// is `homed` elsewhere, one section of that page.
pub(super) fn detail(
    distribution: &Distribution,
    links: Option<&SourceLinks>,
    prefixes: &Prefixes,
    homed: bool,
) -> Result<String> {
    let up = "../"
        .repeat(distribution.route[INDEX_ROUTE.len()..].matches('/').count());
    // A section of another page nests its parts one level deeper.
    let h = |level: usize| "#".repeat(level + usize::from(homed));
    let mut body = if homed {
        "## Distribution\n\n".to_owned()
    } else {
        format!("[Datasets]({up}index.md)\n\n## Distribution\n\n")
    };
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
        body.push_str(&format!(
            "\n{} Schema preview\n\n| # | Field | Type |\n| ---: | --- | --- \
             |\n",
            h(2)
        ));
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
            "\n{} RDF content\n\n{statements} statements.",
            h(2)
        )?;
        if distribution.bytes > MAX_RDF_BYTES {
            writeln!(
                body,
                "\nThe file is larger than the {} of one RDF source, so its \
                 statements are counted but not documented.",
                size(MAX_RDF_BYTES)
            )?;
        }
        usages(
            &mut body,
            prefixes,
            &format!("{} Classes", h(3)),
            "Instances",
            &distribution.classes,
        )?;
        usages(
            &mut body,
            prefixes,
            &format!("{} Predicates", h(3)),
            "Statements",
            &distribution.predicates,
        )?;
    }
    if distribution.statements.is_none() &&
        distribution.rdf() &&
        distribution.bytes > MAX_RDF_BYTES
    {
        writeln!(
            body,
            "\n{} RDF content\n\nThe file is larger than the {} of one RDF \
             source, so its statements are not documented.",
            h(2),
            size(MAX_RDF_BYTES)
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
        "\n{title}\n\n| Term | {column} |\n| --- | ---: |\n"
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
