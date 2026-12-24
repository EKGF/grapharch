//! Escaping of plain prose for inline Markdown, shared by every stage that
//! writes generated Markdown.

/// Escape Markdown punctuation and collapse source whitespace.
pub fn escape(text: &str) -> String {
    let mut result = String::new();
    // Annotation literals are plain prose: source indentation and line wrapping
    // are not significant. Preserve the original literal in the collected RDF.
    for word in text.split_ascii_whitespace() {
        if !result.is_empty() {
            result.push(' ');
        }
        for c in word.chars() {
            if "\\`*_[]<>|".contains(c) {
                result.push('\\');
            }
            result.push(c);
        }
    }
    result
}

/// Escaped text that starts a line, where a dash or a number is a list.
pub fn line(text: &str) -> String {
    let digits = text.len() - text.trim_start_matches(char::is_numeric).len();
    if text.starts_with(['-', '+', '#', '=', '~']) {
        format!("\\{text}")
    } else if digits > 0 && text[digits..].starts_with(['.', ')']) {
        format!("{}\\{}", &text[..digits], &text[digits..])
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::line;

    #[test]
    fn a_text_that_starts_a_line_is_no_list() {
        assert_eq!(line("- not a list"), "\\- not a list");
        assert_eq!(line("1. not a list"), "1\\. not a list");
        assert_eq!(line("2 vessels"), "2 vessels");
        assert_eq!(line("Vessels"), "Vessels");
    }
}
