//! `CREATE TABLE` statements of SQL DDL.
use {super::super::model::Schema, anyhow::Result, regex::Regex};

/// Constraint clauses inside a table body, which are not columns.
const CONSTRAINTS: [&str; 8] = [
    "constraint",
    "primary",
    "foreign",
    "unique",
    "check",
    "index",
    "key",
    "exclude",
];

pub(crate) fn ddl(text: &str) -> Result<Schema> {
    let text = strip_comments(text);
    let create = Regex::new(
        r#"(?i)\bcreate\s+(?:or\s+replace\s+)?(?:(?:global\s+|local\s+)?(?:temporary|temp)\s+)?table\s+(?:if\s+not\s+exists\s+)?((?:[\w$]+|"[^"]+"|`[^`]+`|\[[^\]]+\])(?:\.(?:[\w$]+|"[^"]+"|`[^`]+`|\[[^\]]+\]))*)\s*\("#,
    )?;
    let mut schema = Schema::default();
    for found in create.captures_iter(&text) {
        let name = unquote(&found[1]);
        let body_start = found.get(0).expect("whole match").end();
        let body = balanced(&text[body_start..]);
        if !schema.entity(name) {
            break;
        }
        for item in top_level(body) {
            let first = item.split_whitespace().next().unwrap_or_default();
            if first.is_empty() ||
                CONSTRAINTS.contains(&first.to_ascii_lowercase().as_str())
            {
                continue;
            }
            schema.field(unquote(first))?;
        }
    }
    Ok(schema)
}

fn strip_comments(text: &str) -> String {
    let line = Regex::new(r"--[^\n]*").expect("valid pattern");
    let block = Regex::new(r"(?s)/\*.*?\*/").expect("valid pattern");
    block
        .replace_all(&line.replace_all(text, ""), " ")
        .into_owned()
}

/// The text up to the parenthesis that closes an already opened one.
fn balanced(text: &str) -> &str {
    let mut depth = 1usize;
    let mut quote = None;
    for (index, character) in text.char_indices() {
        match (quote, character) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {},
            (None, '\'' | '"' | '`') => quote = Some(character),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    return &text[..index];
                }
            },
            _ => {},
        }
    }
    text
}

/// Comma-separated items outside nested parentheses.
fn top_level(body: &str) -> Vec<&str> {
    let mut items = Vec::new(); // bounded: one table body.
    let (mut depth, mut start) = (0usize, 0usize);
    for (index, character) in body.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(body[start..index].trim());
                start = index + 1;
            },
            _ => {},
        }
    }
    items.push(body[start..].trim());
    items
}

pub(super) fn unquote(name: &str) -> String {
    name.split('.')
        .map(|part| part.trim_matches(|c| matches!(c, '"' | '`' | '[' | ']')))
        .collect::<Vec<_>>()
        .join(".")
}
