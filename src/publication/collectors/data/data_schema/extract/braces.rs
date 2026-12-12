//! Brace-delimited declaration languages: Protocol Buffers, GraphQL SDL and
//! Prisma, read line by line.
use {super::super::model::Schema, anyhow::Result, regex::Regex};

/// Read declarations whose header matches `header` (capturing the name) and
/// whose fields are the first word of each line inside them.
fn declarations(text: &str, header: &str, field: &str) -> Result<Schema> {
    let header = Regex::new(header)?;
    let field = Regex::new(field)?;
    let mut schema = Schema::default();
    let mut depth = 0usize;
    let mut recording = false;
    for raw in text.lines() {
        let line = raw
            .split("//")
            .next()
            .unwrap_or_default()
            .split('#')
            .next()
            .unwrap_or_default()
            .trim();
        if depth == 0 &&
            let Some(found) = header.captures(line)
        {
            recording = schema.entity(&found[1]);
        } else if depth == 1 &&
            recording &&
            let Some(found) = field.captures(line)
        {
            schema.field(&found[1])?;
        }
        depth += line.matches('{').count();
        depth = depth.saturating_sub(line.matches('}').count());
        if depth == 0 {
            recording = false;
        }
    }
    Ok(schema)
}

pub(crate) fn protobuf(text: &str) -> Result<Schema> {
    declarations(
        text,
        r"^message\s+(\w+)\s*\{",
        r"^(?:(?:optional|required|repeated)\s+)?(?:map\s*<[^>]+>|[\w.]+)\s+(\w+)\s*=\s*\d+",
    )
}

pub(crate) fn graphql(text: &str) -> Result<Schema> {
    declarations(
        text,
        r"^(?:extend\s+)?(?:type|input|interface)\s+(\w+)\b[^{]*\{",
        r"^(\w+)\s*(?:\([^)]*\))?\s*:",
    )
}

pub(crate) fn prisma(text: &str) -> Result<Schema> {
    declarations(text, r"^model\s+(\w+)\s*\{", r"^(\w+)\s+\w")
}
