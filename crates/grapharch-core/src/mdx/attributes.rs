//! The attributes of one JSX tag, and which of them are for readers.
use crate::plain_text::PlainText;

/// The value of an attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Value {
    Text(String),
    /// An expression other than a literal, which is never evaluated.
    Expression,
    /// An attribute without a value.
    Present,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attribute {
    pub(super) name:  String,
    pub(super) value: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Attributes(pub(super) Vec<Attribute>); // bounded: one tag.

/// Attributes whose text is the name of what a component shows.
const TITLES: [&str; 3] = ["title", "name", "label"];
/// Attributes whose text says more about it.
const TEXTS: [&str; 3] = ["summary", "description", "caption"];
/// Attributes that identify what an empty component refers to.
const IDENTITIES: [&str; 2] = ["id", "number"];
/// Attributes that only say how a component looks or behaves.
const PRESENTATION: [&str; 5] = ["className", "class", "style", "key", "ref"];

impl Attributes {
    pub(super) fn text(&self, name: &str) -> Option<&str> {
        self.0.iter().find_map(|attribute| {
            match &attribute.value {
                Value::Text(text)
                    if attribute.name == name && !text.trim().is_empty() =>
                {
                    Some(text.trim())
                },
                _ => None,
            }
        })
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.0.iter().any(|attribute| attribute.name == name)
    }

    fn first(&self, names: &[&str]) -> Option<&str> {
        names.iter().find_map(|name| self.text(name))
    }

    pub(super) fn title(&self) -> Option<&str> { self.first(&TITLES) }

    /// Where the component leads, if that is a safe destination.
    fn destination(&self) -> Option<String> {
        destination(self.first(&["href", "to"])?)
    }

    /// The names of the attributes that hold something a reader is not shown,
    /// other than those that only concern presentation.
    pub(super) fn hidden(&self) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(|attribute| {
                let name = attribute.name.as_str();
                let shown = TITLES.contains(&name) ||
                    TEXTS.contains(&name) ||
                    matches!(name, "alt" | "href" | "to" | "src");
                !(PRESENTATION.contains(&name) ||
                    shown && matches!(attribute.value, Value::Text(_)))
            })
            .map(|attribute| attribute.name.as_str())
    }

    /// The Markdown of what these attributes tell a reader, as paragraphs.
    pub(super) fn paragraphs(&self) -> Vec<String> {
        let mut found = Vec::new(); // bounded: the reader's attributes.
        let source = self.text("src").and_then(destination);
        match (self.title(), self.destination()) {
            (Some(title), Some(to)) => {
                found.push(format!("**[{}](<{to}>)**", prose(title)))
            },
            (Some(title), None) => found.push(format!("**{}**", prose(title))),
            (None, Some(to)) => {
                let label = self
                    .first(&TEXTS)
                    .or(self.text("alt"))
                    .unwrap_or(to.as_str());
                found.push(format!("[{}](<{to}>)", prose(label)));
            },
            (None, None) => {},
        }
        for name in TEXTS {
            if let Some(text) = self.text(name) {
                let text = prose(text);
                if !found.iter().any(|other| other.contains(&text)) {
                    found.push(text);
                }
            }
        }
        match (source, self.text("alt")) {
            (Some(source), alt) => {
                let alt = alt.or(self.title()).unwrap_or_default();
                found.push(format!("![{}](<{source}>)", prose(alt)));
            },
            (None, Some(alt)) if found.is_empty() => found.push(prose(alt)),
            (None, _) => {},
        }
        found
    }

    /// The Markdown of an empty component within a line of text: what it
    /// tells a reader, or else the identity of what it refers to.
    pub(super) fn inline(&self) -> Option<String> {
        let label = self
            .title()
            .or_else(|| self.first(&TEXTS))
            .or_else(|| self.text("alt"));
        if let Some(source) = self.text("src").and_then(destination) {
            return Some(format!(
                "![{}](<{source}>)",
                prose(label.unwrap_or_default())
            ))
        }
        match (label, self.destination()) {
            (label, Some(to)) => {
                let label = label.unwrap_or(&to);
                Some(format!("[{}](<{to}>)", prose(label)))
            },
            (Some(label), None) => Some(prose(label)),
            (None, None) => self.first(&IDENTITIES).map(prose),
        }
    }

    /// Whether [`Self::inline`] shows an identity.
    pub(super) fn shows_identity(&self) -> bool {
        self.title().is_none() &&
            self.first(&TEXTS).is_none() &&
            self.text("alt").is_none() &&
            self.text("src").and_then(destination).is_none() &&
            self.destination().is_none() &&
            self.first(&IDENTITIES).is_some()
    }
}

/// `text` as inert Markdown on one line.
pub(super) fn prose(text: &str) -> String {
    PlainText::new(text).prose().replace("\n\n", " ")
}

/// `value` as a link destination, unless it could run code or end the link.
fn destination(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() ||
        value.contains(|c: char| c.is_control() || matches!(c, '<' | '>'))
    {
        return None
    }
    let scheme = value
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|scheme| !scheme.contains(['/', '?', '#']));
    let safe = scheme.is_none_or(|scheme| {
        ["http", "https", "mailto"]
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    });
    // Markdown decodes character references in a destination, so one that is
    // still there after decoding has to stay text.
    safe.then(|| value.replace('\\', "%5C").replace('&', "&amp;"))
}

/// `text` with the character references JSX decodes in attributes.
pub(super) fn decoded(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        // The longest reference read here is `&#x10ffff;`.
        let end = rest.bytes().take(10).position(|byte| byte == b';');
        match end.and_then(|end| Some((end, character(&rest[1..end])?))) {
            Some((end, character)) => {
                result.push(character);
                rest = &rest[end + 1..];
            },
            None => {
                result.push('&');
                rest = &rest[1..];
            },
        }
    }
    result.push_str(rest);
    result
}

/// The character that the reference `&name;` stands for.
fn character(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(number) => u32::from_str_radix(number, 16),
            None => number.parse(),
        };
        return char::from_u32(code.ok()?)
    }
    Some(match name {
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        _ => return None,
    })
}
