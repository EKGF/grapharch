//! CSS `url()` references in SVG styles: same-document fragments and
//! embedded base64 fonts and raster images are allowed; anything else is an
//! external reference and refused.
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

#[cfg(test)]
#[path = "svg_css_tests.rs"]
mod tests;
