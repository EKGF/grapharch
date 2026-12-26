//! Addresses as Markdown has them.

/// `address` as the destination of a link: Markdown reads a character
/// reference in it, such as `&copy;`, and ends it at some characters.
pub(super) fn destination(address: &str) -> String {
    if address.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || b"-._~:/?#=%+@,".contains(&byte)
    }) {
        return address.to_owned();
    }
    let mut written = String::from("<");
    for character in address.chars() {
        match character {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("%3C"),
            '>' => written.push_str("%3E"),
            '\\' => written.push_str("%5C"),
            '|' => written.push_str("%7C"),
            other => written.push(other),
        }
    }
    written.push('>');
    written
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        pulldown_cmark::{Event, Parser, Tag},
    };

    #[test]
    fn a_destination_is_the_whole_address() {
        let address = "https://x.example/a_b?x=1&copy;=2&y=(z*";
        let link = format!("[a]({})", destination(address));
        assert!(Parser::new(&link).any(|event| matches!(
            event,
            Event::Start(Tag::Link { dest_url, .. }) if &*dest_url == address
        )));
    }
}
