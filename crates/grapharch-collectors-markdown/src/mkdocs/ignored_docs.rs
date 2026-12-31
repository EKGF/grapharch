//! `exclude_docs` and `draft_docs`: the files of the documentation directory
//! that MkDocs leaves out of the website, as lines of a `.gitignore` file.
use {
    super::{extensions::Hints, warning::ImportWarning},
    grapharch_yaml::Value,
};

/// Leave out what the setting `key` names.
pub(super) fn read(
    key: &str,
    value: &Value,
    warnings: &mut Vec<ImportWarning>,
    hints: &mut Hints,
) {
    let Some(lines) = value.as_str() else {
        warnings.push(ImportWarning::not_used(format!(
            "{key}: its value is not text, so the files are still shown"
        )));
        return;
    };
    for line in lines.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('!') {
            // The exclusions of a project have no order, and no exceptions.
            warnings.push(ImportWarning::not_used(format!(
                "{key}: {line} has no effect, so a file that another line \
                 leaves out stays left out"
            )));
        } else {
            hints.exclude(key, &glob(line), warnings);
        }
    }
}

/// The glob relative to the documentation directory that a line of a
/// `.gitignore` file means: only a line with a slash before its end starts at
/// that directory.
fn glob(line: &str) -> String {
    let path = line.strip_prefix('/').unwrap_or(line);
    let name = path.strip_suffix('/').unwrap_or(path);
    if line.starts_with('/') || name.contains('/') {
        path.to_owned()
    } else {
        format!("**/{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_without_an_inner_slash_matches_at_any_depth() {
        for (line, expected) in [
            ("drafts/", "**/drafts/"),
            ("*.tmp.md", "**/*.tmp.md"),
            ("/notes.md", "notes.md"),
            ("/drafts/", "drafts/"),
            ("guide/old.md", "guide/old.md"),
            ("**/old/", "**/old/"),
        ] {
            assert_eq!(glob(line), expected, "{line}");
        }
    }

    #[test]
    fn exceptions_and_unreadable_lines_are_warnings() {
        let mut warnings = Vec::new();
        let mut hints = Hints::default();
        read(
            "exclude_docs",
            &Value::String(
                "# comment\n\n*.tmp.md\n!keep.tmp.md\n../up\n".into(),
            ),
            &mut warnings,
            &mut hints,
        );
        assert_eq!(hints.exclude_patterns, ["**/*.tmp.md"]);
        assert_eq!(warnings.len(), 2);
    }
}
