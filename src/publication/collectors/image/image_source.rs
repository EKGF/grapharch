//! Source-level helpers for rewriting one authored Markdown image in place.
use anyhow::Result;

/// The byte index of the `]` that closes the alternative text of `raw`, an
/// image's source text starting at its `!`.
pub(in crate::publication::collectors) fn alt_end(raw: &str) -> Result<usize> {
    let mut depth = 0;
    let mut escaped = false;
    for (index, ch) in raw.char_indices().skip(1) {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '[' {
            depth += 1;
        }
        if ch == ']' {
            depth -= 1;
            if depth == 0 {
                return Ok(index);
            }
        }
    }
    anyhow::bail!("image rewrite requires a bracketed alternative text")
}

/// `{alt}](<{url}> "{title}")`, with `title` escaped for a Markdown title.
pub(in crate::publication::collectors) fn image(
    alt: &str,
    url: &str,
    title: &str,
) -> String {
    format!(
        "{alt}](<{url}> \"{}\")",
        title.replace('\\', "\\\\").replace('"', "\\\"")
    )
}
