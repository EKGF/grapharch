//! Escaping of plain prose for inline Markdown, shared by every stage that
//! writes generated Markdown.

/// Escape Markdown punctuation and collapse source whitespace.
pub(crate) fn escape(text: &str) -> String {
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
