//! The application tags of a YAML document.
use serde_saphyr::granit_parser::{Event, Parser};

/// The first application tag (`!name`) that `text` puts on a node, as
/// written. [`from_str`](super::from_str) reads such a node as untagged
/// data, so a source that must not carry one asks here. Nothing is reported
/// past a syntax error, which reading the document reports.
pub fn first_local_tag(text: &str) -> Option<String> {
    Parser::new_from_str(text)
        .map_while(Result::ok)
        .find_map(|(event, _)| {
            let (Event::Scalar { tag, .. } |
            Event::SequenceStart { tag, .. } |
            Event::MappingStart { tag, .. }) = event
            else {
                return None;
            };
            let tag = tag?;
            (tag.handle() == "!").then(|| format!("!{}", tag.suffix()))
        })
}
