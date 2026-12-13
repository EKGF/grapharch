//! Appendix letters and the titles of generated appendices, numbered after
//! the selected appendix placements; and the code language of a non-Markdown
//! fragment format.
use {
    super::model::Plan,
    anyhow::{Result, ensure},
};

pub(in crate::publication::renderers) fn letter(mut number: u32) -> String {
    let mut output = String::new();
    while number > 0 {
        number -= 1;
        output.insert(0, (b'A' + (number % 26) as u8) as char);
        number /= 26;
    }
    output
}

pub(in crate::publication::renderers) fn code_language(
    format: &str,
) -> Result<&'static str> {
    match format {
        "text/plain" => Ok("text"),
        "application/ld+json" | "application/json" => Ok("json"),
        "application/sparql-query" => Ok("sparql"),
        "application/n-triples" | "text/turtle" => Ok("text"),
        _ => anyhow::bail!("unsupported fragment format {format}"),
    }
}

/// Number the report after the selected appendix placements, across pages.
pub(in crate::publication::renderers) async fn quality_appendix_title(
    plan: &Plan,
) -> Result<String> {
    generated_appendix_title(plan, "Quality issues", 0).await
}

/// Closing provenance follows authored appendices and the optional quality
/// report.
pub(in crate::publication::renderers) async fn provenance_appendix_title(
    plan: &Plan,
) -> Result<String> {
    generated_appendix_title(
        plan,
        "Document provenance",
        u32::from(!plan.quality.is_empty()),
    )
    .await
}

async fn generated_appendix_title(
    plan: &Plan,
    title: &str,
    preceding_generated: u32,
) -> Result<String> {
    let entries = crate::publication::core::dataset::Dataset::logical_pattern(
        &plan.handle.snapshot,
        &format!(
            "{} {} ?entry . ?entry {} ?placement",
            plan.handle.id,
            crate::publication::core::namespace::term("entry"),
            crate::publication::core::namespace::term("placement")
        ),
        0,
    );
    let kinds = plan.source.pattern(
        &format!(
            "?placement {} \"appendix\"",
            crate::publication::core::namespace::term("sectionKind")
        ),
        1,
    );
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT (COUNT(DISTINCT ?placement) AS ?count) WHERE {{ {entries} \
             {kinds} }}"
        ))
        .await?;
    let row = rows
        .next()
        .await?
        .ok_or_else(|| anyhow::anyhow!("appendix count missing"))?;
    let oxrdf::Term::Literal(value) = &row["count"] else {
        anyhow::bail!("appendix count must be a literal")
    };
    let count = value.value().parse::<u32>()?;
    ensure!(
        rows.next().await?.is_none(),
        "appendix count must be singular"
    );
    let next = count
        .checked_add(1 + preceding_generated)
        .ok_or_else(|| anyhow::anyhow!("appendix count overflow"))?;
    Ok(format!("{}. {title}", letter(next)))
}
