//! Split a page into literal text, tags, expressions and module code, from
//! start to end. Code, whether in a fence or within a line, is literal.
use {
    super::{
        attributes::Value,
        tags::{Tag, TagReader},
    },
    std::collections::HashMap,
};

/// A part of a page. `at` is its first byte and `end` the one after it.
#[derive(Debug)]
pub(super) struct Piece {
    pub(super) at:   usize,
    pub(super) end:  usize,
    pub(super) kind: Kind,
}

#[derive(Debug)]
pub(super) enum Kind {
    /// Markdown, copied as it is.
    Text,
    /// A fenced block, copied as it is.
    Code,
    /// The start of an element, or an element without content.
    Open(Tag),
    Close(String),
    /// An expression whose value is this text.
    Literal(String),
    /// An expression that would have to be evaluated.
    Expression,
    /// A comment, or JavaScript that imports or exports.
    Nothing,
    /// JavaScript that imports other pages under these names.
    Imports(Vec<String>),
}

pub(super) struct Scanner<'a> {
    text:      &'a str,
    bytes:     &'a [u8],
    at:        usize,
    /// Where the literal text that is not yet a piece begins.
    literal:   usize,
    pieces:    Vec<Piece>, // bounded: one per byte of the page.
    /// The runs of backticks from here to the end of the block, by length.
    ticks:     HashMap<usize, Vec<usize>>, // bounded: one block.
    ticks_end: usize,
    /// Bytes that scans without a result may still read. Beyond them the
    /// rest of the page is text, so that reading it stays linear.
    allowance: usize,
}

/// Leading spaces, quotation marks and list markers of a line.
fn container(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut at = 0;
    loop {
        while bytes
            .get(at)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'>'))
        {
            at += 1;
        }
        let digits = bytes[at..]
            .iter()
            .take(9)
            .take_while(|b| b.is_ascii_digit())
            .count();
        let marker = match bytes.get(at + digits) {
            Some(b'-' | b'*' | b'+') if digits == 0 => 1,
            Some(b'.' | b')') if digits > 0 => digits + 1,
            _ => return at,
        };
        match bytes.get(at + marker) {
            Some(b' ' | b'\t') => at += marker + 1,
            _ => return at,
        }
    }
}

/// The character and length of the fence that `text` starts with.
fn fence(text: &str) -> Option<(u8, usize)> {
    let mark = *text.as_bytes().first()?;
    let length = text.bytes().take_while(|b| *b == mark).count();
    let fence = match mark {
        b'`' => length >= 3 && !text[length..].contains('`'),
        b'~' => length >= 3,
        b'$' => length == 2 && text[length..].trim().is_empty(),
        _ => false,
    };
    fence.then_some((mark, length))
}

impl<'a> Scanner<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
            literal: 0,
            pieces: Vec::new(),
            ticks: HashMap::new(),
            ticks_end: 0,
            allowance: text.len().saturating_mul(4) + 4096,
        }
    }

    pub(super) fn pieces(mut self) -> Vec<Piece> {
        let mut blank = true;
        while self.at < self.bytes.len() {
            let start = self.at;
            let line = self.line(start);
            // Code or a tag may end within a line.
            if start > 0 && self.bytes[start - 1] != b'\n' {
                self.inline(start + line.len());
                continue
            }
            if line.trim().is_empty() {
                self.at += line.len();
                blank = true;
                continue
            }
            let inner = start + container(line);
            if let Some((mark, length)) = fence(self.line(inner).trim_end()) {
                self.fenced(start, mark, length);
                blank = false;
                continue
            }
            if blank && self.module() {
                continue
            }
            blank = false;
            self.inline(start + line.len());
        }
        self.flush(self.bytes.len());
        self.pieces
    }

    /// The line from `at`, with its end.
    fn line(&self, at: usize) -> &'a str {
        let rest = &self.text[at..];
        &rest[..rest.find('\n').map_or(rest.len(), |end| end + 1)]
    }

    /// Make the text before `end` a piece.
    fn flush(&mut self, end: usize) {
        if self.literal < end {
            self.pieces
                .push(Piece { at: self.literal, end, kind: Kind::Text });
        }
        self.literal = end;
    }

    fn push(&mut self, end: usize, kind: Kind) {
        self.flush(self.at);
        self.pieces.push(Piece { at: self.at, end, kind });
        self.at = end;
        self.literal = end;
    }

    fn fenced(&mut self, start: usize, mark: u8, length: usize) {
        self.at = start;
        let mut end = start + self.line(start).len();
        while end < self.bytes.len() {
            let line = self.line(end);
            end += line.len();
            let inner = line.trim_start_matches([' ', '\t', '>']);
            let marks = inner.bytes().take_while(|b| *b == mark).count();
            if marks >= length && inner[marks..].trim().is_empty() {
                break
            }
        }
        self.push(end, Kind::Code);
    }

    /// Read JavaScript that imports or exports, which starts a block and ends
    /// at the first blank line outside its brackets.
    fn module(&mut self) -> bool {
        let line = self.line(self.at);
        let word = |line: &str, words: &[&str]| {
            words.iter().any(|word| {
                line.strip_prefix(word).is_some_and(|rest| {
                    !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                })
            })
        };
        let module = if let Some(rest) = line.strip_prefix("import ") {
            let rest = rest.trim_start();
            rest.starts_with(['"', '\'', '{', '*']) ||
                line.contains(" from ") && line.contains(['"', '\''])
        } else if let Some(rest) = line.strip_prefix("export ") {
            rest.trim_start().starts_with(['{', '*']) ||
                word(rest.trim_start(), &[
                    "const", "let", "var", "function", "default", "class",
                    "async",
                ]) && rest.contains(['=', '(', '{', ';', '"', '\''])
        } else {
            false
        };
        if !module {
            return false
        }
        let mut names = Vec::new(); // bounded: one module block.
        let mut depth = 0i64;
        let mut end = self.at;
        let mut first_blank = None;
        while end < self.bytes.len() {
            let line = self.line(end);
            if line.trim().is_empty() {
                if depth <= 0 {
                    break
                }
                first_blank.get_or_insert(end);
            }
            if first_blank.is_some() {
                if self.allowance < line.len() {
                    end = first_blank.unwrap_or(end);
                    break
                }
                self.allowance -= line.len();
            }
            if let Some(rest) = line.strip_prefix("import ") &&
                let Some((name, from)) = rest.split_once(" from ") &&
                from.contains(".md")
            {
                names.push(name.trim().to_owned());
            }
            for byte in line.bytes() {
                match byte {
                    b'{' | b'(' | b'[' => depth += 1,
                    b'}' | b')' | b']' => depth -= 1,
                    _ => {},
                }
            }
            end += line.len();
        }
        if depth > 0 &&
            let Some(blank) = first_blank
        {
            end = blank;
        }
        self.push(
            end,
            if names.is_empty() {
                Kind::Nothing
            } else {
                Kind::Imports(names)
            },
        );
        true
    }

    /// Read from here to `end`, the end of a line, or beyond it to the end of
    /// what starts there.
    fn inline(&mut self, end: usize) {
        while self.at < end {
            match self.bytes[self.at] {
                b'\\' => {
                    self.at += 1;
                    self.at += self.text[self.at..]
                        .chars()
                        .next()
                        .filter(char::is_ascii_punctuation)
                        .map_or(0, char::len_utf8);
                },
                b'`' => self.at = self.code_span(),
                b'$' => self.at = self.formula(end),
                b'{' => self.expression(),
                b'<' => self.angle(),
                _ => self.at += 1,
            }
        }
    }

    /// The end of the code within the line that starts here, or of the
    /// backticks when they start none.
    fn code_span(&mut self) -> usize {
        if self.at >= self.ticks_end {
            self.index_ticks();
        }
        let length = self.bytes[self.at..]
            .iter()
            .take_while(|b| **b == b'`')
            .count();
        let after = self.at + length;
        self.ticks
            .get(&length)
            .and_then(|runs| runs.get(runs.partition_point(|run| *run < after)))
            .map_or(after, |close| close + length)
    }

    /// Find the runs of backticks up to the next blank line.
    fn index_ticks(&mut self) {
        self.ticks.clear();
        let mut end = self.at;
        loop {
            let line = self.line(end);
            let next = end > self.at;
            if line.is_empty() ||
                next && (line.trim().is_empty() ||
                    fence(line[container(line)..].trim_end()).is_some())
            {
                break
            }
            end += line.len();
        }
        let mut at = self.at;
        while at < end {
            let length = self.bytes[at..end]
                .iter()
                .take_while(|b| **b == b'`')
                .count();
            if length > 0 {
                self.ticks.entry(length).or_default().push(at);
            }
            at += length.max(1);
        }
        self.ticks_end = end;
    }

    /// The end of the formula within this line that starts here, or of its
    /// first dollar sign when none does.
    fn formula(&mut self, end: usize) -> usize {
        let after = self.at + 1;
        if self.text[self.at..end].starts_with("$$") {
            return self.text[after + 1..end]
                .find("$$")
                .map_or(after + 1, |close| after + close + 3)
        }
        let rest = &self.bytes[after..end];
        if self.allowance < rest.len() ||
            rest.first().is_none_or(|b| {
                b.is_ascii_whitespace() || b.is_ascii_digit() || *b == b'$'
            })
        {
            return after
        }
        match rest.iter().position(|b| *b == b'$') {
            Some(close) if !rest[close - 1].is_ascii_whitespace() => {
                after + close + 1
            },
            _ => {
                self.allowance -= rest.len();
                after
            },
        }
    }

    fn expression(&mut self) {
        // `{#name}` names a heading, as documentation tools write it.
        let rest = &self.text[self.at..];
        if let Some(name) = rest.strip_prefix("{#") {
            let length = name
                .bytes()
                .take_while(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')
                })
                .count();
            if length > 0 && name[length..].starts_with('}') {
                self.at += length + 3;
                return
            }
        }
        let mut reader = TagReader::new(self.text, self.at, self.allowance);
        match reader.expression() {
            Some(value) => {
                let source = &self.text[self.at + 1..reader.at - 1];
                let kind = match value {
                    Value::Text(text) => Kind::Literal(text),
                    _ if reader.only_comments(source) => Kind::Nothing,
                    _ => Kind::Expression,
                };
                self.push(reader.at, kind);
            },
            None => {
                self.allowance = self.allowance.saturating_sub(reader.read());
                self.at += 1;
            },
        }
    }

    fn angle(&mut self) {
        let rest = &self.text[self.at..];
        if rest.starts_with("<!--") {
            if self.allowance >= rest.len() {
                if let Some(end) = rest.find("-->") {
                    self.at += end + 3;
                    return
                }
                self.allowance -= rest.len();
            }
            self.at += 1;
            return
        }
        let mut reader = TagReader::new(self.text, self.at, self.allowance);
        if let Some(end) = reader.autolink() {
            self.at = end;
            return
        }
        match reader.tag() {
            Some(kind) => self.push(reader.at, kind),
            None => {
                self.allowance = self.allowance.saturating_sub(reader.read());
                self.at += 1;
            },
        }
    }
}
