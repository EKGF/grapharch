//! The top-level keys of the first object of a JSON or JSON Lines file.
use {
    super::Preview,
    anyhow::Result,
    tokio::io::{AsyncRead, AsyncReadExt},
};

/// Most bytes read to find the first object's keys.
const MAX_PREFIX_BYTES: u64 = 64 * 1024;

/// The keys of the first object: the document itself, or the first element
/// of a top-level array. A preview stops at `MAX_PREFIX_BYTES`, keeping the
/// keys seen so far, and records nothing for scalars.
pub(crate) async fn keys(reader: impl AsyncRead + Unpin) -> Result<Preview> {
    let mut bytes = Vec::new(); // bounded: MAX_PREFIX_BYTES.
    reader
        .take(MAX_PREFIX_BYTES)
        .read_to_end(&mut bytes)
        .await?;
    let (names, complete) =
        Scanner { bytes: &bytes, position: 0 }.object_keys();
    let mut preview = Preview::of_names(names);
    preview.truncated |= !complete;
    Ok(preview)
}

struct Scanner<'a> {
    bytes:    &'a [u8],
    position: usize,
}

impl Scanner<'_> {
    fn peek(&mut self) -> Option<u8> {
        while let Some(&byte) = self.bytes.get(self.position) {
            if !byte.is_ascii_whitespace() {
                return Some(byte);
            }
            self.position += 1;
        }
        None
    }

    /// The keys, and whether the first object closed within the prefix.
    fn object_keys(mut self) -> (Vec<String>, bool) {
        let mut keys = Vec::new(); // bounded: the prefix bytes.
        if self.peek() == Some(b'[') {
            self.position += 1;
        }
        if self.peek() != Some(b'{') {
            return (keys, true);
        }
        self.position += 1;
        let mut depth = 1usize;
        let mut expect_key = true;
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    let Some(text) = self.string() else {
                        return (keys, false)
                    };
                    if depth == 1 && expect_key {
                        keys.push(text);
                        expect_key = false;
                    }
                    continue;
                },
                b'{' | b'[' => depth += 1,
                b'}' | b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return (keys, true);
                    }
                },
                b',' if depth == 1 => expect_key = true,
                _ => {},
            }
            self.position += 1;
        }
        (keys, false)
    }

    /// A string at the cursor, unescaped, or `None` when it is cut off.
    fn string(&mut self) -> Option<String> {
        let start = self.position;
        self.position += 1;
        let mut escaped = false;
        while let Some(&byte) = self.bytes.get(self.position) {
            self.position += 1;
            match byte {
                b'\\' if !escaped => escaped = true,
                b'"' if !escaped => {
                    return serde_json::from_slice(
                        &self.bytes[start..self.position],
                    )
                    .ok();
                },
                _ => escaped = false,
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn first_object_keys_ignore_nested_and_later_records() {
        let preview = super::keys(
            &b"[{\"id\":1,\"tags\":{\"x\":[1]},\"na\\\"me\":\"a\"},{\"z\":0}]"
                [..],
        )
        .await
        .unwrap();
        let names: Vec<_> =
            preview.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["id", "tags", "na\"me"]);
        assert!(!preview.truncated);
        let lines = super::keys(&b"{\"a\":1}\n{\"b\":2}\n"[..]).await.unwrap();
        assert_eq!(lines.fields.len(), 1);
    }
}
