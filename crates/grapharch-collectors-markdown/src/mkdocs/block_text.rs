//! The lines of a configuration that are text of a top-level setting, such as
//! the patterns below `exclude_docs: |`. A `!` or `*` there is no YAML tag or
//! alias.

/// Tells for each next line of a configuration whether it is such text.
#[derive(Default)]
pub(super) struct BlockText {
    inside: bool,
}

impl BlockText {
    /// Whether `line`, the next one, is text.
    pub(super) fn holds(&mut self, line: &str) -> bool {
        let outermost = !line.trim().is_empty() && !line.starts_with(' ');
        if outermost {
            self.inside = Self::starts(line);
            return false;
        }
        self.inside
    }

    /// Whether `line` is a plain key whose value is a block of text.
    fn starts(line: &str) -> bool {
        let Some((key, value)) = line.split_once(": ") else {
            return false;
        };
        let value = value.split(" #").next().unwrap_or(value).trim();
        key.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-') &&
            value.strip_prefix(['|', '>']).is_some_and(|rest| {
                rest.chars()
                    .all(|ch| ch.is_ascii_digit() || matches!(ch, '+' | '-'))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lines_below_a_top_level_text_block_are_text() {
        let mut text = BlockText::default();
        for (line, expected) in [
            ("exclude_docs: |  # patterns", false),
            ("  *.tmp.md", true),
            ("", true),
            ("  !keep.md", true),
            ("nav:", false),
            ("  - *alias", false),
            ("note: >-", false),
            ("  * item", true),
            ("title: a | b", false),
            ("  *alias", false),
        ] {
            assert_eq!(text.holds(line), expected, "{line}");
        }
    }
}
