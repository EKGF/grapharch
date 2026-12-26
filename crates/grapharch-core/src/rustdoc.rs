//! Rustdoc-native link spellings, without executing Rust or interpreting
//! templates.
pub mod scope;
pub mod tree;
use pulldown_cmark::{BrokenLink, Event, Parser, Tag};

pub(crate) struct Path {
    pub name: String,
    pub kind: Option<String>,
}
impl Path {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let decoded = percent_encoding::percent_decode_str(value)
            .decode_utf8()
            .ok()?;
        let value = decoded.trim().trim_matches('`');
        let (kind, value) = match value.split_once('@') {
            Some((kind, path)) => {
                (
                    Some(
                        match kind {
                            "fn" | "function" => "function",
                            "mod" | "module" => "module",
                            "const" | "constant" => "constant",
                            "tyalias" | "typealias" => "type alias",
                            other => other,
                        }
                        .to_owned(),
                    ),
                    path,
                )
            },
            None => (None, value),
        };
        if value.len() > 4096 ||
            value.chars().filter(|c| *c == '<').count() > 48
        {
            return None
        }
        let (kind, value) = if let Some(path) = value
            .strip_suffix("!()")
            .or_else(|| value.strip_suffix("!{}"))
            .or_else(|| value.strip_suffix("![]"))
            .or_else(|| value.strip_suffix('!'))
        {
            (kind.or(Some("macro".into())), path)
        } else if let Some(path) = value.strip_suffix("()") {
            (kind.or(Some("function".into())), path)
        } else {
            (kind, value)
        };
        if value.contains(['/', '[', ']']) {
            return None
        }
        let path = syn::parse_str::<syn::Path>(value).ok()?;
        if path.segments.is_empty() {
            return None
        }
        let name = path
            .segments
            .iter()
            .map(|s| s.ident.to_string().trim_start_matches("r#").to_owned())
            .collect::<Vec<_>>()
            .join("::"); // bounded: one reference in a capped Markdown fragment.
        Some(Self { name, kind })
    }
}
/// How a page writes what may be a link to a Rust item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written<'a> {
    /// Brackets without a destination, as in `[Name]`. CommonMark reads them
    /// as ordinary text.
    Shortcut(&'a str),
    /// The destination of a link, as in `[text](Name)`.
    Destination(&'a str),
}

impl<'a> Written<'a> {
    /// The path, with the backticks around a code shortcut.
    pub fn path(self) -> &'a str {
        match self {
            Self::Shortcut(path) | Self::Destination(path) => path,
        }
    }

    /// Whether it is spelled as a Rust path, and not as a word that may as
    /// well be prose or the address of a page.
    pub fn is_certain(self) -> bool {
        match self {
            Self::Shortcut(path) => path.contains(['`', ':', '@', '(', '!']),
            Self::Destination(path) => {
                path.contains("::") || path.contains('@')
            },
        }
    }

    /// Whether a Rust path can be written like this at all.
    pub fn is_path(self) -> bool { Path::parse(self.path()).is_some() }
}

/// Whether the `#[cfg]` predicate `condition` holds only in the tests of a
/// crate, which rustdoc does not read.
pub fn is_test_only(condition: &str) -> bool {
    let condition: String = condition.split_whitespace().collect();
    let mut open = vec![condition.as_str()]; // bounded: one attribute.
    while let Some(condition) = open.pop() {
        if condition == "test" {
            return true
        }
        for call in ["cfg", "all"] {
            if let Some(inner) = condition
                .strip_prefix(call)
                .and_then(|rest| rest.strip_prefix('('))
                .and_then(|rest| rest.strip_suffix(')'))
            {
                let mut depth = 0;
                open.extend(inner.split(|c| {
                    match c {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {},
                    }
                    c == ',' && depth == 0
                }));
            }
        }
    }
    false
}

/// The events of `body`, a page on which `links` tells what links to a Rust
/// item, or none for a page outside every crate.
pub fn events(
    body: &str,
    links: Option<&dyn Fn(Written<'_>) -> bool>,
) -> Vec<Event<'static>> {
    let is_link = |written: Written<'_>| {
        written.is_path() && links.is_some_and(|links| links(written))
    };
    let mut callback = |link: BrokenLink<'_>| {
        (!body[link.span.clone()].starts_with("![") &&
            is_link(Written::Shortcut(&link.reference)))
        .then(|| {
            (
                format!("rustdoc:{}", link.reference.trim_matches('`')).into(),
                "".into(),
            )
        })
    };
    Parser::new_with_broken_link_callback(
        body,
        super::markdown::options(),
        Some(&mut callback),
    )
    .map(|event| {
        let mut event = event.into_static();
        if let Event::Start(Tag::Link { dest_url, .. }) = &mut event &&
            !dest_url.starts_with("rustdoc:") &&
            is_link(Written::Destination(dest_url))
        {
            *dest_url = format!("rustdoc:{dest_url}").into();
        }
        event
    })
    .collect() // bounded: one caller-capped Markdown fragment.
}

/// Every item path that the source comment `text` links to.
pub fn linked_paths(text: &str) -> Vec<String> {
    if !text.contains('[') {
        return Vec::new()
    }
    let mut callback = |link: BrokenLink<'_>| {
        Path::parse(&link.reference)
            .map(|_| (link.reference.into_string().into(), "".into()))
    };
    Parser::new_with_broken_link_callback(
        text,
        super::markdown::options(),
        Some(&mut callback),
    )
    .filter_map(|event| {
        let Event::Start(Tag::Link { dest_url, .. }) = event else {
            return None
        };
        Path::parse(&dest_url).map(|path| path.name)
    })
    .collect() // bounded: one capped source comment.
}

/// Keep source comments inert except for their native item links.
pub fn annotation(text: &str, scope: &str) -> String {
    let mut callback = |link: BrokenLink<'_>| {
        Path::parse(&link.reference).map(|_| {
            (
                format!("rustdoc:{}", link.reference.trim_matches('`')).into(),
                "".into(),
            )
        })
    };
    let parser = Parser::new_with_broken_link_callback(
        text,
        super::markdown::options(),
        Some(&mut callback),
    );
    let mut replacements: Vec<_> = parser
        .reference_definitions()
        .iter()
        .filter(|(_, definition)| Path::parse(&definition.dest).is_some())
        .map(|(_, definition)| (definition.span.clone(), String::new()))
        .collect(); // bounded: one capped source comment.
    let mut events = parser.into_offset_iter();
    while let Some((event, range)) = events.next() {
        let Event::Start(Tag::Link { dest_url, .. }) = event else {
            continue
        };
        if !dest_url.starts_with("rustdoc:") && Path::parse(&dest_url).is_none()
        {
            continue
        }
        let mut label = String::new();
        for (event, _) in events.by_ref() {
            match event {
                Event::End(pulldown_cmark::TagEnd::Link) => break,
                Event::Text(text) => label.push_str(&inert(&text)),
                Event::Code(text) => {
                    let tick = "`".repeat(
                        text.split(|c| c != '`')
                            .map(str::len)
                            .max()
                            .unwrap_or(0) +
                            1,
                    );
                    label.push_str(&format!("{tick}{text}{tick}"));
                },
                Event::SoftBreak | Event::HardBreak => label.push(' '),
                _ => {},
            }
        }
        let target = dest_url.strip_prefix("rustdoc:").unwrap_or(&dest_url);
        const ESCAPE: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
            .add(b' ')
            .add(b'<')
            .add(b'>')
            .add(b'`');
        let target = percent_encoding::utf8_percent_encode(target, ESCAPE);
        let scope = percent_encoding::utf8_percent_encode(
            scope,
            percent_encoding::NON_ALPHANUMERIC,
        );
        replacements.push((
            range,
            format!("[{label}](<rustdoc:{target}?scope={scope}>)"),
        ));
    }
    replacements.sort_by_key(|(range, _)| range.start);
    let mut out = String::new();
    let mut cursor = 0;
    for (range, replacement) in replacements {
        assert!(
            range.start >= cursor,
            "overlapping Rustdoc link ranges"
        );
        out.push_str(&inert(&text[cursor..range.start]));
        out.push_str(&replacement);
        cursor = range.end;
    }
    out.push_str(&inert(&text[cursor..]));
    out
}
fn inert(text: &str) -> String {
    let leading = if text.starts_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    let trailing = if text.ends_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    let text_body = crate::plain_text::PlainText::new(text)
        .prose()
        .replace('#', "\\#")
        .replace('{', "&#123;")
        .replace('}', "&#125;")
        .replace(':', "&#58;");
    format!("{leading}{text_body}{trailing}")
}

#[cfg(test)]
mod tests {
    use super::is_test_only;

    #[test]
    fn a_condition_is_for_tests_when_nothing_else_meets_it() {
        for (condition, expected) in [
            ("cfg (test)", true),
            ("cfg (all (test , unix))", true),
            (
                "cfg (all (unix , all (feature = \"tide\" , test)))",
                true,
            ),
            ("cfg (any (test , feature = \"tide\"))", false),
            ("cfg (not (test))", false),
            ("cfg (unix)", false),
        ] {
            assert_eq!(is_test_only(condition), expected, "{condition}");
        }
    }
}
