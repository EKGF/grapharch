//! Django and SQLAlchemy model classes, recognised lexically.
use {super::super::model::Schema, anyhow::Result, regex::Regex};

/// Classes deriving a Django `Model` or a SQLAlchemy declarative base, and
/// their class-level column assignments.
pub(crate) fn orm(text: &str) -> Result<Schema> {
    let class = Regex::new(r"^class\s+(\w+)\s*\(([^)]*)\)\s*:")?;
    let django = Regex::new(r"^\s+(\w+)\s*=\s*models\.\w+(?:Field|Key)\s*\(")?;
    let alchemy = Regex::new(
        r"^\s+(\w+)\s*(?::\s*Mapped\[[^=]*\])?\s*=\s*(?:\w+\.)?(?:Column|mapped_column|relationship)\s*\(",
    )?;
    let declarative = Regex::new(r"\b(?:Base|DeclarativeBase|db\.Model)\b")?;
    let mut schema = Schema::default();
    let mut current: Option<bool> = None; // Some(django) inside a model class.
    for line in text.lines() {
        if let Some(found) = class.captures(line) {
            let bases = &found[2];
            let is_django = bases.contains("models.Model");
            let is_alchemy = declarative.is_match(bases);
            current = (is_django || is_alchemy).then_some(is_django);
            if current.is_some() && !schema.entity(&found[1]) {
                break;
            }
            continue;
        }
        if !line.starts_with(char::is_whitespace) && !line.trim().is_empty() {
            current = None;
            continue;
        }
        let pattern = match current {
            Some(true) => &django,
            Some(false) => &alchemy,
            None => continue,
        };
        if let Some(found) = pattern.captures(line) {
            schema.field(&found[1])?;
        }
    }
    Ok(schema)
}
