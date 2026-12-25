//! Read one JSX tag or expression. A reader stops at the first thing that is
//! not JSX, and never reads more than it is allowed to.
use super::{
    attributes::{Attribute, Attributes, Value, decoded},
    scan::Kind,
};

/// The start of an element.
#[derive(Debug)]
pub(super) struct Tag {
    /// Nothing for a fragment.
    pub(super) name:       String,
    pub(super) attributes: Attributes,
    pub(super) empty:      bool,
}

impl Tag {
    /// Whether this names a component rather than an HTML element.
    pub(super) fn is_component(name: &str) -> bool {
        name.contains('.') || name.starts_with(|c: char| c.is_uppercase())
    }
}

pub(super) struct TagReader<'a> {
    text:          &'a str,
    bytes:         &'a [u8],
    start:         usize,
    pub(super) at: usize,
    limit:         usize,
}

impl<'a> TagReader<'a> {
    pub(super) fn new(text: &'a str, at: usize, allowance: usize) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            start: at,
            at,
            limit: at.saturating_add(allowance).min(text.len()),
        }
    }

    /// How many bytes were read.
    pub(super) fn read(&self) -> usize { self.at - self.start + 1 }

    fn peek(&self) -> Option<u8> {
        (self.at < self.limit).then(|| self.bytes[self.at])
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn space(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn name(&mut self, more: &[u8]) -> Option<&'a str> {
        let from = self.at;
        while self.peek().is_some_and(|b| {
            b.is_ascii_alphanumeric() ||
                matches!(b, b'_' | b'$') ||
                self.at > from && more.contains(&b)
        }) {
            self.at += 1;
        }
        (self.at > from && !self.bytes[from].is_ascii_digit())
            .then(|| &self.text[from..self.at])
    }

    /// The end of a link in angle brackets, which JSX has none of.
    pub(super) fn autolink(&mut self) -> Option<usize> {
        let mut at = self.at + 1;
        let scheme = at;
        while at < self.limit &&
            (self.bytes[at].is_ascii_alphanumeric() ||
                matches!(self.bytes[at], b'+' | b'-' | b'.')) &&
            at - scheme < 32
        {
            at += 1;
        }
        if at - scheme < 2 || at >= self.limit || self.bytes[at] != b':' {
            return None
        }
        while at < self.limit {
            match self.bytes[at] {
                b'>' => return Some(at + 1),
                b'<' | b'"' | b'{' => return None,
                b if b.is_ascii_whitespace() => return None,
                _ => at += 1,
            }
        }
        None
    }

    pub(super) fn tag(&mut self) -> Option<Kind> {
        self.at += 1;
        let close = self.eat(b'/');
        if self.eat(b'>') {
            return Some(
                if close {
                    Kind::Close(String::new())
                } else {
                    Kind::Open(Tag {
                        name:       String::new(),
                        attributes: Attributes::default(),
                        empty:      false,
                    })
                },
            )
        }
        let name = self.name(b".:-")?.to_owned();
        if close {
            self.space();
            return self.eat(b'>').then_some(Kind::Close(name))
        }
        let mut attributes = Attributes::default();
        loop {
            let from = self.at;
            self.space();
            if self.eat(b'>') {
                return Some(Kind::Open(Tag { name, attributes, empty: false }))
            }
            if self.eat(b'/') {
                self.space();
                return self.eat(b'>').then_some(Kind::Open(Tag {
                    name,
                    attributes,
                    empty: true,
                }))
            }
            if self.peek() == Some(b'{') {
                self.expression()?;
                attributes.0.push(Attribute {
                    name:  "...".into(),
                    value: Value::Expression,
                });
                continue
            }
            if self.at == from {
                return None
            }
            let name = self.name(b":-")?.to_owned();
            self.space();
            let value = if self.eat(b'=') {
                self.space();
                self.value()?
            } else {
                Value::Present
            };
            attributes.0.push(Attribute { name, value });
        }
    }

    fn value(&mut self) -> Option<Value> {
        match self.peek()? {
            quote @ (b'"' | b'\'') => {
                self.at += 1;
                let from = self.at;
                while self.peek()? != quote {
                    self.at += 1;
                }
                self.at += 1;
                Some(Value::Text(decoded(
                    &self.text[from..self.at - 1],
                )))
            },
            b'{' => self.expression(),
            _ => None,
        }
    }

    /// Read `{…}`, whose brackets, strings and comments are balanced.
    pub(super) fn expression(&mut self) -> Option<Value> {
        let from = self.at + 1;
        let mut depth = 0usize;
        loop {
            match self.peek()? {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        self.at += 1;
                        break
                    }
                },
                quote @ (b'"' | b'\'' | b'`') => {
                    self.string(quote)?;
                    continue
                },
                b'/' if self.bytes.get(self.at + 1) == Some(&b'*') => {
                    let rest = &self.text[self.at..self.limit_boundary()];
                    let end = rest.get(2..).and_then(|rest| rest.find("*/"));
                    match end {
                        Some(end) => self.at += end + 4,
                        None => {
                            self.at = self.limit;
                            return None
                        },
                    }
                    continue
                },
                _ => {},
            }
            self.at += 1;
        }
        Some(literal(self.text[from..self.at - 1].trim()))
    }

    /// The last character boundary within the limit.
    fn limit_boundary(&self) -> usize {
        let mut limit = self.limit;
        while !self.text.is_char_boundary(limit) {
            limit -= 1;
        }
        limit
    }

    /// Read a string. An apostrophe in the text of an element within an
    /// expression starts none: a plain string ends with its line.
    fn string(&mut self, quote: u8) -> Option<()> {
        let from = self.at;
        self.at += 1;
        loop {
            match self.peek()? {
                b'\\' => self.at += 2,
                b'\n' if quote != b'`' => {
                    self.at = from + 1;
                    return Some(())
                },
                byte => {
                    self.at += 1;
                    if byte == quote {
                        return Some(())
                    }
                },
            }
        }
    }

    /// Whether the expression `source` holds comments and nothing else.
    pub(super) fn only_comments(&self, source: &str) -> bool {
        let mut rest = source.trim();
        while let Some(comment) = rest.strip_prefix("/*") {
            let Some((_, after)) = comment.split_once("*/") else {
                return false
            };
            rest = after.trim_start();
        }
        rest.is_empty()
    }
}

/// The value of the expression `source`, if it is a literal.
fn literal(source: &str) -> Value {
    if !source.is_empty() &&
        source.len() <= 32 &&
        source.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return Value::Text(source.to_owned())
    }
    let mut characters = source.chars();
    let Some(quote @ ('"' | '\'' | '`')) = characters.next() else {
        return Value::Expression
    };
    let mut text = String::new();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                match characters.next() {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some(c @ ('\\' | '"' | '\'' | '`' | '$' | '{')) => {
                        text.push(c)
                    },
                    _ => return Value::Expression,
                }
            },
            '$' if quote == '`' && characters.as_str().starts_with('{') => {
                return Value::Expression
            },
            _ if character == quote => {
                return if characters.as_str().is_empty() {
                    Value::Text(text)
                } else {
                    Value::Expression
                }
            },
            _ => text.push(character),
        }
    }
    Value::Expression
}
