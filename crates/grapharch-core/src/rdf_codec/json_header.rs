//! Recognising an OWL/JSON document and its form from its first bytes.
use super::OwlSyntax;

/// The opening of an OWL/JSON document: a JSON object whose first member is
/// the format version `owlJson`.
pub(super) struct JsonHeader<'a> {
    /// The text after the object's opening brace.
    members: &'a str,
}

impl<'a> JsonHeader<'a> {
    /// The header `text` opens with, or `None` when it is not OWL/JSON.
    pub(super) fn of(text: &'a str) -> Option<Self> {
        let members = text.strip_prefix('{')?;
        members
            .trim_start()
            .starts_with("\"owlJson\"")
            .then_some(Self { members })
    }

    /// The form of the document: a header object that holds `axioms` is the
    /// pretty form. When the text ends inside the header, a line feed in it
    /// shows the pretty form, because the line form's header is one line.
    pub(super) fn syntax(&self) -> Option<OwlSyntax> {
        let mut rest = self.members;
        let mut depth = 1u32;
        while let Some(at) = rest.find(['"', '{', '[', '}', ']']) {
            let (token, after) = rest[at..].split_at(1);
            rest = after;
            match token {
                "{" | "[" => depth += 1,
                "\"" => {
                    let Some(end) = Self::string_end(rest) else {
                        break
                    };
                    if depth == 1 && &rest[..end] == "axioms" {
                        return Some(OwlSyntax::OwlJson)
                    }
                    rest = &rest[end + 1..];
                },
                _ => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(OwlSyntax::OwlJsonLines)
                    }
                },
            }
        }
        Some(
            if self.members.contains('\n') {
                OwlSyntax::OwlJson
            } else {
                OwlSyntax::OwlJsonLines
            },
        )
    }

    /// The offset of the quote that ends the string `text` starts inside.
    fn string_end(text: &str) -> Option<usize> {
        let mut escaped = false;
        text.bytes().position(|byte| {
            let ends = byte == b'"' && !escaped;
            escaped = byte == b'\\' && !escaped;
            ends
        })
    }
}
