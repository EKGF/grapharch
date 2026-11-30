//! The header row of a CSV or TSV file.
use {
    super::Preview,
    anyhow::{Context, Result, ensure},
    tokio::io::{AsyncRead, AsyncReadExt},
};

/// Most bytes read to find the header row.
const MAX_HEADER_BYTES: u64 = 64 * 1024;

/// The first record of a delimited file, read from at most
/// `MAX_HEADER_BYTES`.
pub(crate) async fn header(
    reader: impl AsyncRead + Unpin,
    delimiter: u8,
) -> Result<Preview> {
    let mut bytes = Vec::new(); // bounded: MAX_HEADER_BYTES.
    reader
        .take(MAX_HEADER_BYTES)
        .read_to_end(&mut bytes)
        .await?;
    let text = std::str::from_utf8(match std::str::from_utf8(&bytes) {
        Ok(_) => &bytes,
        // A read cut inside a multibyte character: keep the valid prefix.
        Err(error) if error.error_len().is_none() => {
            &bytes[..error.valid_up_to()]
        },
        Err(error) => {
            return Err(error).context("delimited header is not UTF-8")
        },
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (names, complete) = record(text, char::from(delimiter));
    ensure!(
        complete || (bytes.len() as u64) < MAX_HEADER_BYTES,
        "delimited header row exceeds {MAX_HEADER_BYTES} bytes"
    );
    Ok(Preview::of_names(names))
}

/// The fields of the first record, and whether it ended within `text`.
fn record(text: &str, delimiter: char) -> (Vec<String>, bool) {
    let mut fields = Vec::new(); // bounded: one header row of MAX_HEADER_BYTES.
    let mut field = String::new();
    let mut quoted = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                field.push('"');
            },
            '"' if field.is_empty() || quoted => quoted = !quoted,
            '\r' | '\n' if !quoted => {
                fields.push(std::mem::take(&mut field));
                return (fields, true);
            },
            c if c == delimiter && !quoted => {
                fields.push(std::mem::take(&mut field))
            },
            c => field.push(c),
        }
    }
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
    }
    (fields, false)
}

#[cfg(test)]
mod tests {
    use super::record;

    #[test]
    fn quoted_fields_keep_delimiters_and_quotes() {
        assert_eq!(record("a,\"b,c\",\"d\"\"e\"\n1,2,3\n", ',').0, [
            "a", "b,c", "d\"e"
        ]);
        assert_eq!(record("x\ty\r\n", '\t').0, ["x", "y"]);
    }
}
