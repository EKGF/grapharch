//! CSS `url()` references in SVG styles: same-document fragments and
//! embedded base64 fonts and raster images are allowed; anything else is an
//! external reference, refused by a strict build and removed, rule by rule,
//! with a warning by a lenient one.
use anyhow::{Result, bail, ensure};

/// Largest embedded resource.
const MAX_EMBEDDED_BYTES: usize = 4 * 1024 * 1024;

/// The media types an SVG style may embed: fonts and raster images, never
/// markup, scripts or nested SVG.
const EMBEDDABLE: [&str; 14] = [
    "font/woff2",
    "font/woff",
    "font/ttf",
    "font/otf",
    "font/sfnt",
    "application/font-woff2",
    "application/font-woff",
    "application/x-font-woff",
    "application/x-font-ttf",
    "application/font-sfnt",
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
];

/// Check every `url()` of `compact` (lowercase CSS without whitespace) and
/// return it with the embedded resources removed, so later checks for
/// external schemes cannot match inside base64 data.
pub(crate) fn without_embedded(compact: &str) -> Result<String> {
    let mut output = String::with_capacity(compact.len());
    let mut rest = compact;
    while let Some(start) = rest.find("url(") {
        output.push_str(&rest[..start + 4]);
        let tail = &rest[start + 4..];
        let end = tail
            .find(')')
            .ok_or_else(|| anyhow::anyhow!("unterminated CSS url() in SVG"))?;
        let argument = tail[..end].trim_matches(|c| c == '"' || c == '\'');
        if argument.starts_with('#') {
            output.push_str(argument);
        } else if let Some(data) = argument.strip_prefix("data:") {
            embedded(data)?;
            output.push('#');
        } else {
            bail!("SVG escaped or external CSS URLs are unsupported")
        }
        output.push(')');
        rest = &tail[end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

/// A `data:` URL body: an allowed media type, base64 encoded, within budget.
fn embedded(data: &str) -> Result<()> {
    let Some((header, payload)) = data.split_once(',') else {
        bail!("an embedded SVG resource has no data")
    };
    let mut parameters = header.split(';');
    let media = parameters.next().unwrap_or_default();
    ensure!(
        EMBEDDABLE.contains(&media),
        "SVG styles may embed only fonts and raster images, not {media}"
    );
    ensure!(
        parameters.any(|parameter| parameter == "base64"),
        "an embedded SVG resource must be base64 encoded"
    );
    ensure!(
        payload.len() <= MAX_EMBEDDED_BYTES,
        "an embedded SVG resource exceeds {MAX_EMBEDDED_BYTES} bytes"
    );
    ensure!(
        !payload.is_empty() &&
            payload.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() ||
                    matches!(byte, b'+' | b'/' | b'=')
            }),
        "an embedded SVG resource is not valid base64"
    );
    Ok(())
}

/// An SVG whose `<style>` rules that reference external or unsupported
/// resources were removed, for builds that keep going with a warning
/// instead of failing. Rules that pass the checks are kept byte for byte.
pub(crate) struct LenientStyles {
    bytes:   Vec<u8>,
    dropped: usize,
}

impl LenientStyles {
    /// Remove every offending rule from every `<style>` element of `svg`.
    pub(crate) fn apply(svg: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(svg)?;
        let lower = text.to_ascii_lowercase();
        let mut output = String::with_capacity(text.len());
        let mut dropped = 0;
        let mut at = 0;
        while let Some(open) = lower[at..].find("<style").map(|i| at + i) {
            let Some(tag_end) = lower[open..].find('>').map(|i| open + i + 1)
            else {
                bail!("unterminated SVG style element")
            };
            if lower[..tag_end].ends_with("/>") {
                output.push_str(&text[at..tag_end]);
                at = tag_end;
                continue;
            }
            let Some(close) =
                lower[tag_end..].find("</style").map(|i| tag_end + i)
            else {
                bail!("unterminated SVG style element")
            };
            output.push_str(&text[at..tag_end]);
            let css = &text[tag_end..close];
            let (prefix, body, suffix) = match css
                .trim_start()
                .strip_prefix("<![CDATA[")
                .and_then(|inner| inner.trim_end().strip_suffix("]]>"))
            {
                Some(inner) => ("<![CDATA[", inner, "]]>"),
                None => ("", css, ""),
            };
            output.push_str(prefix);
            for rule in rules(body)? {
                if acceptable(rule) {
                    output.push_str(rule);
                } else {
                    dropped += 1;
                }
            }
            output.push_str(suffix);
            at = close;
        }
        output.push_str(&text[at..]);
        Ok(Self { bytes: output.into_bytes(), dropped })
    }

    /// How many rules were removed.
    pub(crate) fn dropped(&self) -> usize { self.dropped }

    pub(crate) fn into_bytes(self) -> Vec<u8> { self.bytes }
}

/// The top-level statements of a style sheet: at-rules ending in `;`, and
/// rules or nested at-rules ending at their matching `}`.
fn rules(css: &str) -> Result<Vec<&str>> {
    let mut rules = Vec::new(); // bounded: one style element of a <=8 MiB image.
    let (mut start, mut depth) = (0, 0usize);
    for (index, character) in css.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                ensure!(depth > 0, "unbalanced braces in SVG style");
                depth -= 1;
                if depth == 0 {
                    rules.push(&css[start..=index]);
                    start = index + 1;
                }
            },
            ';' if depth == 0 => {
                rules.push(&css[start..=index]);
                start = index + 1;
            },
            _ => {},
        }
    }
    ensure!(depth == 0, "unbalanced braces in SVG style");
    rules.push(&css[start..]);
    Ok(rules)
}

/// Whether a style statement passes the checks a strict build applies.
fn acceptable(rule: &str) -> bool {
    let lower = rule.to_ascii_lowercase();
    if lower.contains('\\') {
        return false;
    }
    let compact: String =
        lower.chars().filter(|c| !c.is_whitespace()).collect();
    without_embedded(&compact).is_ok_and(|compact| {
        !compact.contains("@import") &&
            !compact.contains("http") &&
            !compact.contains("file:") &&
            !compact.contains("data:")
    })
}

#[cfg(test)]
#[path = "svg_css_tests.rs"]
mod tests;
