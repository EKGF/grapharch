//! Write the pieces of a page as Markdown.
use {
    super::{
        attributes::{Value, prose},
        names::{NamesOn, PageNames},
        scan::{Kind, Piece, Scanner},
        tags::Tag,
    },
    crate::{
        anchor,
        content_blocks::Boundary,
        limits::PAGE_SUBJECTS,
        markdown::heading_ids::{HeadingIds, HeadingRule},
    },
    anyhow::Result,
    std::{
        collections::{BTreeMap, BTreeSet},
        ops::Range,
    },
};

/// Elements deeper than this are text.
const DEPTH: usize = 64;
/// Most callouts of one page, and how deep they nest; the text of others is
/// ordinary text.
const CALLOUTS: usize = 128;
const CALLOUT_DEPTH: usize = 8;
/// Anchors one page has when its next block gets none; the others are for the
/// page's own.
const ANCHORS: usize = PAGE_SUBJECTS / 2;
/// Most components and problems of one page that are told apart.
const REPORTED: usize = 128;

/// An MDX page as Markdown.
#[derive(Debug, Default)]
pub struct MdxPage {
    pub markdown:   String,
    /// The components that GraphArch does not know, by name.
    pub components: Vec<ComponentUse>, // bounded: REPORTED.
    /// What is shown as it is written, since it is no JSX or is not run.
    pub problems:   Vec<Problem>, // bounded: REPORTED.
    pub names:      PageNames,
}

/// How a page uses one unknown component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComponentUse {
    pub name:   String,
    pub uses:   usize,
    /// Attributes with something that is not shown.
    pub hidden: BTreeSet<String>, // bounded: REPORTED.
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The line of the page, from 1.
    pub line: usize,
    pub text: String,
}

impl MdxPage {
    /// Read `body`, a page without its front matter, which starts after
    /// `skipped` lines of its file and refers to `names`.
    pub fn read(
        body: &str,
        skipped: usize,
        names: NamesOn<'_>,
    ) -> Result<Self> {
        let pieces = Scanner::new(body).pieces();
        let mut writer = Writer {
            body,
            partners: Writer::partners(&pieces),
            pieces: &pieces,
            lines: Line::all(body),
            skipped,
            names,
            anchors: BTreeSet::new(),
            page: Self::default(),
            components: BTreeMap::new(),
            pages: BTreeSet::new(),
            callouts: 0,
            callout_depth: 0,
        };
        let markdown = writer.write(0..pieces.len())?;
        let mut page = writer.page;
        page.markdown = markdown;
        page.components = writer.components.into_values().collect();
        Ok(page)
    }
}

struct Writer<'a> {
    body:          &'a str,
    pieces:        &'a [Piece],
    /// The other tag of each element.
    partners:      Vec<Option<usize>>, // bounded: the pieces.
    lines:         Vec<Line<'a>>, // bounded: the page.
    skipped:       usize,
    names:         NamesOn<'a>,
    /// The names that already lead somewhere on this page.
    anchors:       BTreeSet<String>, // bounded: ANCHORS.
    page:          MdxPage,
    components:    BTreeMap<String, ComponentUse>, // bounded: REPORTED.
    /// Names that stand for other pages.
    pages:         BTreeSet<String>, // bounded: the page.
    callouts:      usize,
    callout_depth: usize,
}

/// Where a line has text, between the space around it.
struct Line<'a> {
    indent: &'a str,
    text:   Range<usize>,
    /// The start of the next line.
    end:    usize,
}

impl<'a> Line<'a> {
    fn all(body: &'a str) -> Vec<Self> {
        let mut start = 0;
        body.split_inclusive('\n')
            .map(|line| {
                let text = line.trim_start();
                let indent = line.len() - text.len();
                let from = start + indent;
                start += line.len();
                Self {
                    indent: &line[..indent],
                    text:   from..from + text.trim_end().len(),
                    end:    start,
                }
            })
            .collect() // bounded: the page.
    }

    fn starts_with(&self, at: usize) -> bool { self.text.start == at }

    fn ends_with(&self, end: usize) -> bool { self.text.end == end }
}

/// What an element becomes.
enum Role {
    /// Nothing but its content.
    Transparent,
    Callout(&'static str),
    Details,
    Unknown,
    /// An HTML element, which the reader of the Markdown decides on.
    Html,
}

impl Role {
    fn of(name: &str) -> Self {
        match name {
            "" | "div" | "section" | "article" | "center" => Self::Transparent,
            "Note" => Self::Callout("note"),
            "Tip" => Self::Callout("tip"),
            "Info" => Self::Callout("info"),
            "Warning" => Self::Callout("warning"),
            "Caution" => Self::Callout("caution"),
            "Danger" => Self::Callout("danger"),
            "details" => Self::Details,
            _ if Tag::is_component(name) => Self::Unknown,
            _ => Self::Html,
        }
    }
}

impl<'a> Writer<'a> {
    fn line_index(&self, at: usize) -> usize {
        self.lines.partition_point(|line| line.end <= at)
    }

    fn line_of(&self, at: usize) -> &Line<'a> {
        &self.lines[self.line_index(at)]
    }

    fn partners(pieces: &[Piece]) -> Vec<Option<usize>> {
        let mut partners = vec![None; pieces.len()];
        let mut open: Vec<(usize, &str)> = Vec::new(); // bounded: DEPTH.
        for (index, piece) in pieces.iter().enumerate() {
            match &piece.kind {
                Kind::Open(tag) if !tag.empty && open.len() < DEPTH => {
                    open.push((index, &tag.name));
                },
                Kind::Close(name) => {
                    if let Some(at) =
                        open.iter().rposition(|(_, other)| other == name)
                    {
                        partners[open[at].0] = Some(index);
                        partners[index] = Some(open[at].0);
                        open.truncate(at);
                    }
                },
                _ => {},
            }
        }
        partners
    }

    /// Whether the lines from `first` to `end` continue a paragraph: a line
    /// next to them has text other than a tag.
    fn within_paragraph(&self, first: usize, end: usize) -> bool {
        let text = |index: usize| {
            self.lines
                .get(index)
                .map(|line| &self.body[line.text.clone()])
                .is_some_and(|text| {
                    !text.is_empty() &&
                        !text.starts_with('<') &&
                        !text.ends_with('>')
                })
        };
        self.line_index(first).checked_sub(1).is_some_and(text) ||
            text(self.line_index(end - 1) + 1)
    }

    fn write(&mut self, range: Range<usize>) -> Result<String> {
        let mut out = String::new();
        let mut at = range.start;
        while at < range.end {
            let piece = &self.pieces[at];
            let source = &self.body[piece.at..piece.end];
            match &piece.kind {
                Kind::Text | Kind::Code => out.push_str(source),
                Kind::Nothing => {},
                Kind::Imports(names) => {
                    self.pages.extend(names.iter().cloned())
                },
                Kind::Literal(text) => {
                    let edge = |edge: bool| if edge { " " } else { "" };
                    out.push_str(edge(text.starts_with(char::is_whitespace)));
                    let inner = prose(text);
                    if !inner.is_empty() {
                        out.push_str(&inner);
                        out.push_str(edge(text.ends_with(char::is_whitespace)));
                    }
                },
                Kind::Expression => {
                    self.problem(piece.at, "an expression is not evaluated");
                    out.push_str(&code(&source[1..source.len() - 1]));
                },
                Kind::Close(name) => {
                    if Tag::is_component(name) {
                        self.problem(
                            piece.at,
                            &format!("</{name}> ends nothing"),
                        );
                        out.push_str("&lt;");
                        out.push_str(&source[1..]);
                    } else if !name.is_empty() {
                        out.push_str(source);
                    }
                },
                Kind::Open(tag) => {
                    let end = self.partners[at];
                    if tag.empty || end.is_some() {
                        self.element(&mut out, at, tag, end)?;
                        at = end.unwrap_or(at);
                    } else if Tag::is_component(&tag.name) {
                        self.problem(
                            piece.at,
                            &format!("<{}> has no end tag", tag.name),
                        );
                        out.push_str("&lt;");
                        out.push_str(&source[1..]);
                    } else if !tag.name.is_empty() {
                        out.push_str(&html(tag, source));
                    }
                },
            }
            at += 1;
        }
        Ok(out)
    }

    /// Write the element whose start is piece `at`, and whose end is piece
    /// `end` unless it is empty.
    fn element(
        &mut self,
        out: &mut String,
        at: usize,
        tag: &Tag,
        end: Option<usize>,
    ) -> Result<()> {
        let first = self.pieces[at].at;
        let last = &self.pieces[end.unwrap_or(at)];
        let block = self.line_of(first).starts_with(first) &&
            self.line_of(last.end - 1).ends_with(last.end) &&
            !(tag.empty && self.within_paragraph(first, last.end));
        let indent = if block {
            self.line_of(first).indent
        } else {
            ""
        };
        let role = Role::of(&tag.name);
        if matches!(role, Role::Html) {
            // Its tags stay where they are, around Markdown.
            out.push_str(&html(tag, &self.body[first..self.pieces[at].end]));
            if let Some(end) = end {
                out.push_str(&self.write(at + 1..end)?);
                out.push_str(&self.body[last.at..last.end]);
            }
            return Ok(())
        }
        let callout = match &role {
            Role::Callout(category) => Some((*category, false)),
            Role::Details => Some(("note", true)),
            _ => None,
        }
        .filter(|_| {
            block &&
                end.is_some() &&
                self.callouts < CALLOUTS &&
                self.callout_depth < CALLOUT_DEPTH
        });
        if matches!(role, Role::Unknown) && self.pages.contains(&tag.name) {
            self.problem(
                first,
                &format!(
                    "<{}> stands for another page, whose content is not shown \
                     here",
                    tag.name
                ),
            );
        }
        let mut content = at + 1..end.unwrap_or(at + 1);
        let mut title = tag.attributes.title().map(str::to_owned);
        if matches!(role, Role::Details) &&
            let Some(summary) = self.summary(&content)
        {
            let text = self.write(summary.start + 1..summary.end)?;
            title = Some(plain(&text));
            content.start = summary.end + 1;
        }
        if let Some((category, collapsible)) = callout {
            self.callouts += 1;
            self.callout_depth += 1;
            let body = self.write(content)?;
            self.callout_depth -= 1;
            let title =
                title.filter(|title| title.len() <= 512).unwrap_or_else(|| {
                    if collapsible {
                        "Details".to_owned()
                    } else {
                        tag.name.clone()
                    }
                });
            let start = Boundary::Admonition {
                category: category.into(),
                title,
                collapsible,
                expanded: !collapsible || tag.attributes.has("open"),
            }
            .markdown()?;
            let body = Dedented::new(&body, indent);
            let text = format!(
                "{start}{}{}",
                body.text,
                Boundary::End.markdown()?
            );
            place(out, indent, body.indent, &text);
            return Ok(())
        }
        if block {
            let mut text = match role {
                Role::Transparent => String::new(),
                Role::Details => {
                    title
                        .map(|title| format!("**{}**\n\n", prose(&title)))
                        .unwrap_or_default()
                },
                _ => {
                    let mut text = self.heading(tag, end.is_some());
                    text.push_str("\n\n");
                    text
                },
            };
            self.unknown(tag, block);
            let body = self.write(content)?;
            let body = Dedented::new(&body, indent);
            text.push_str(&body.text);
            place(out, indent, body.indent, &text);
            return Ok(())
        }
        let head = match role {
            Role::Transparent => None,
            Role::Details => title.map(|title| prose(&title)),
            _ if end.is_some() && tag.attributes.shows_identity() => None,
            _ => self.inline(tag, out),
        };
        self.unknown(tag, block);
        out.push_str(head.as_deref().unwrap_or(""));
        let content = self.write(content)?;
        if head.is_some() && !content.trim().is_empty() {
            out.push(' ');
        }
        out.push_str(&content);
        Ok(())
    }

    /// What a component that is a block tells readers before its content.
    fn heading(&mut self, tag: &Tag, content: bool) -> String {
        let mut paragraphs = tag.attributes.paragraphs();
        let Some(id) = tag.attributes.text("id").filter(|_| content) else {
            return paragraphs.join("\n\n");
        };
        self.page.names.blocks.push(id.to_owned());
        let title = tag.attributes.title();
        // The text of a reference is also beside what it refers to.
        if self.names.referenced(id) {
            let id = prose(id);
            match paragraphs.first_mut() {
                Some(first) if title.is_some() => {
                    *first = format!("**{id}** — {first}");
                },
                _ => paragraphs.insert(0, format!("**{id}**")),
            }
        }
        let mut text = String::new();
        if self.names.known() &&
            anchor::valid(id) &&
            self.anchors.len() < ANCHORS &&
            self.anchors.insert(id.to_owned())
        {
            text = format!("[]({}{id})", anchor::PREFIX);
            // Links may also name the block as they would a heading that has
            // its id and title.
            let heading = title.map(|title| {
                HeadingIds::default()
                    .next(&format!("{id} — {title}"), HeadingRule::Github)
            });
            if let Some(heading) = heading
                .as_deref()
                .map(|heading| heading.trim_end_matches('-'))
                .filter(|heading| anchor::valid(heading))
                .filter(|heading| self.anchors.insert((*heading).to_owned()))
            {
                text.push_str(&format!("[]({}{heading})", anchor::PREFIX));
            }
        }
        text.push_str(&paragraphs.join("\n\n"));
        text
    }

    /// What a component within a line shows, after the text `before`.
    fn inline(&mut self, tag: &Tag, before: &str) -> Option<String> {
        let text = tag.attributes.inline()?;
        let Some(id) = tag
            .attributes
            .text("id")
            .filter(|_| tag.empty && tag.attributes.shows_identity())
        else {
            return Some(text);
        };
        self.page.names.references.push(id.to_owned());
        Some(match self.names.destination(id) {
            // One link cannot hold another.
            Some(to) if !within_brackets(before) => format!("[{text}](<{to}>)"),
            _ => text,
        })
    }

    /// The `summary` that the element with this content starts with.
    fn summary(&self, content: &Range<usize>) -> Option<Range<usize>> {
        for at in content.clone() {
            let piece = &self.pieces[at];
            match &piece.kind {
                Kind::Text
                    if self.body[piece.at..piece.end].trim().is_empty() => {},
                Kind::Open(tag) if tag.name == "summary" => {
                    return Some(at..self.partners[at]?)
                },
                _ => return None,
            }
        }
        None
    }

    /// Note the use of a component, if it is one GraphArch does not know.
    fn unknown(&mut self, tag: &Tag, block: bool) {
        if !matches!(Role::of(&tag.name), Role::Unknown) ||
            self.pages.contains(&tag.name)
        {
            return
        }
        if !self.components.contains_key(&tag.name) &&
            self.components.len() >= REPORTED
        {
            return
        }
        let used = self.components.entry(tag.name.clone()).or_default();
        used.name.clone_from(&tag.name);
        used.uses += 1;
        let identity = !block && tag.empty && tag.attributes.shows_identity();
        for name in tag.attributes.hidden() {
            let shown = identity && matches!(name, "id" | "number") ||
                name == "id" &&
                    tag.attributes
                        .text("id")
                        .is_some_and(|id| self.anchors.contains(id));
            if !shown && used.hidden.len() < REPORTED {
                used.hidden.insert(name.to_owned());
            }
        }
    }

    fn problem(&mut self, at: usize, text: &str) {
        if self.page.problems.len() < REPORTED {
            self.page.problems.push(Problem {
                line: self.skipped + self.line_index(at) + 1,
                text: text.to_owned(),
            });
        }
    }
}

/// Write `text`, which is a block of its own, with `indent` before each line,
/// in place of an element whose line starts with `before`.
fn place(out: &mut String, before: &str, indent: &str, text: &str) {
    if out.ends_with(before) {
        out.truncate(out.len() - before.len());
    }
    out.push('\n');
    for line in text.trim_matches('\n').split('\n') {
        if !line.trim().is_empty() {
            out.push_str(indent);
            out.push_str(line);
        }
        out.push('\n');
    }
}

/// The content of an element without the indentation that all of its lines
/// share.
struct Dedented<'a> {
    text:   String,
    /// The indentation of the element's tag, or that of its content if that
    /// is less, so that no line ever has more than it was written with.
    indent: &'a str,
}

impl<'a> Dedented<'a> {
    fn new(text: &str, indent: &'a str) -> Self {
        // The first line follows a tag, so its indentation says nothing.
        let shared = text
            .split('\n')
            .skip(1)
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
            .min();
        let mut lines = text.split('\n');
        let first = lines.next().unwrap_or("");
        let mut result = first.trim_start_matches([' ', '\t']).to_owned();
        for line in lines {
            result.push('\n');
            result.push_str(line.get(shared.unwrap_or(0)..).unwrap_or(""));
        }
        Self {
            text:   result,
            indent: shared
                .and_then(|shared| indent.get(..shared))
                .unwrap_or(indent),
        }
    }
}

/// Whether `text` ends within square brackets, which may be those of a link.
/// Only the end of its last paragraph counts.
fn within_brackets(text: &str) -> bool {
    let mut from = text.len().saturating_sub(512);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let text = &text[from..];
    let text = &text[text.rfind("\n\n").unwrap_or(0)..];
    let mut depth = 0usize;
    let mut escaped = false;
    for byte in text.bytes() {
        match byte {
            _ if escaped => {},
            b'[' => depth += 1,
            b']' => depth = depth.saturating_sub(1),
            _ => {},
        }
        escaped = byte == b'\\' && !escaped;
    }
    depth > 0
}

/// `source` as code within a line.
fn code(source: &str) -> String {
    let source = source.split_whitespace().collect::<Vec<_>>().join(" "); // bounded: one expression.
    let longest = source.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let ticks = "`".repeat(longest + 1);
    format!("{ticks} {source} {ticks}")
}

/// `markdown` as the plain text of a title.
fn plain(markdown: &str) -> String {
    use pulldown_cmark::{Event, Parser};
    let mut text = String::new();
    for event in Parser::new(markdown.trim()) {
        match event {
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {},
        }
    }
    text.trim().to_owned()
}

/// The start tag of an HTML element, without what only JavaScript can read.
fn html(tag: &Tag, source: &str) -> String {
    let expressions = tag
        .attributes
        .0
        .iter()
        .any(|attribute| attribute.value == Value::Expression);
    if !expressions {
        return source.to_owned()
    }
    let mut text = format!("<{}", tag.name);
    for attribute in &tag.attributes.0 {
        match &attribute.value {
            Value::Text(value) => {
                let value = value
                    .replace('&', "&amp;")
                    .replace('"', "&quot;")
                    .replace('<', "&lt;");
                text.push_str(&format!(" {}=\"{value}\"", attribute.name));
            },
            Value::Present => {
                text.push(' ');
                text.push_str(&attribute.name);
            },
            Value::Expression => {},
        }
    }
    text.push_str(if tag.empty { " />" } else { ">" });
    text
}
