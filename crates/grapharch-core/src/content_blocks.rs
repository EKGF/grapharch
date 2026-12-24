//! Typed, presentation-independent boundaries retained in Markdown fragments.
//! Ordinary Markdown between boundaries remains visible to reference
//! collectors.
use {
    anyhow::{Result, ensure},
    serde::{Deserialize, Serialize},
};
pub const LANGUAGE: &str = "grapharch-content";
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Boundary {
    Alternatives,
    CardGroup,
    Figure {
        max_width_px: Option<u16>,
    },
    Caption,
    Alternative {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slug:  Option<String>,
    },
    Admonition {
        category:    String,
        title:       String,
        collapsible: bool,
        expanded:    bool,
    },
    /// A numbered, captioned figure holding one or more tables. Its label
    /// is the target of [`TABLE_REFERENCE`] links.
    TableFigure {
        caption: String,
        label:   String,
    },
    /// A table whose cells carry full Markdown blocks. Rows are implied:
    /// every `columns.len()` consecutive cells form one row.
    Table {
        columns: Vec<TableColumn>,
    },
    /// A tree drawn from one nested list of links, in which bold text is
    /// the thing the page is about. Renderers that draw no tree show the
    /// list.
    Tree {
        /// What the tree is of, for readers who cannot see it.
        label: String,
    },
    /// Text in which code spans are badges: the kind of the thing named
    /// before them. Renderers without badges show the code spans.
    Badges,
    /// One sentence that sums up what the page is about, in the words of the
    /// person it is for. Renderers show it larger than the text around it.
    Sentence,
    /// What one thing has to do with others, as a nested list: each item
    /// names a relationship in bold and says in italics what it means, and
    /// the list beneath it has the other things, whose code spans are
    /// badges. Renderers that draw no rows show the list.
    Relations,
    /// A Markdown table whose rows are a tree: each row's first cell starts
    /// with one [`OUTLINE_LEVEL`] per level it is beneath the top. Renderers
    /// that draw no outline show the cell with that indentation.
    Outline,
    /// How something stands: a share in bold, the sentences that say of what,
    /// and a list of the groups it is the mean of. Code spans that are a
    /// [`Measure`](crate::measure::Measure) are bars with their text.
    Score,
    /// Questions about many things, as a nested list like that of
    /// [`Self::Relations`]: beneath each question its measure, which is a bar
    /// with its text, and what does not meet it.
    Checks,
    /// Markdown tables of one list. Code spans that are measures are bars
    /// with their text, emphasized text is one of the values of its column,
    /// and bold text is a note beneath the rest of its cell. A website lets
    /// readers choose the rows by the values of the `filters`; without its
    /// script, and elsewhere, all rows are there.
    Listing {
        /// Headings of columns, which a table may leave out.
        // bounded: a table has eight columns at most.
        filters: Vec<String>,
    },
    /// What is around one thing: a list of groups that lead to it, the thing
    /// in bold, and a list of groups that it leads to. Each group has a name
    /// in bold, its size as a code span, and a list of links. Renderers that
    /// draw nothing show the lists.
    Surroundings {
        /// What it shows, for readers who cannot see it.
        label: String,
    },
    /// One table cell; the Markdown up to its end boundary is its content.
    Cell,
    End,
}

/// A header cell and the share of the table width its column takes.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableColumn {
    pub title:   String,
    pub percent: u8,
}

/// An em space, the indentation of one level in an [`Boundary::Outline`].
pub const OUTLINE_LEVEL: char = '\u{2003}';

/// Links to this prefix followed by a table figure label are numbered
/// cross-references; their link text is the reference in renderers that
/// do not number tables.
pub const TABLE_REFERENCE: &str = "urn:grapharch:table:";

/// The table figure label a cross-reference destination names.
pub fn table_reference(destination: &str) -> Option<&str> {
    destination
        .strip_prefix(TABLE_REFERENCE)
        .filter(|label| crate::anchor::valid(label))
}
pub fn tab_slug(title: &str) -> String {
    let title = title.replace('&', " and ");
    title
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>() // bounded: words of a validated tab title.
        .join("-")
}

pub fn valid_tab_slug(slug: &str) -> bool {
    !slug.is_empty() &&
        slug.len() <= 220 &&
        slug.split('-').all(|word| {
            !word.is_empty() &&
                word.bytes()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit())
        })
}

impl Boundary {
    pub fn markdown(&self) -> Result<String> {
        Ok(format!(
            "\n```{LANGUAGE}\n{}\n```\n\n",
            serde_json::to_string(self)?
        ))
    }

    pub fn parse(source: &str) -> Result<Self> {
        ensure!(
            source.len() <= 4096,
            "content boundary exceeds byte budget"
        );
        let value: Self = serde_json::from_str(source)?;
        match &value {
            Self::Figure { max_width_px: Some(width) } => {
                ensure!(
                    (1..=2048).contains(width),
                    "figure width must be 1–2048 pixels"
                )
            },
            Self::Alternative { title, slug } => {
                ensure!(
                    !title.is_empty() && title.len() <= 512,
                    "invalid alternative title"
                );
                if let Some(slug) = slug {
                    ensure!(
                        valid_tab_slug(slug),
                        "invalid content tab slug {slug:?}"
                    );
                }
            },
            Self::Admonition { category, title, .. } => {
                ensure!(
                    !category.is_empty() &&
                        category.len() <= 64 &&
                        category.chars().all(|c| {
                            c.is_ascii_alphanumeric() || c == '-' || c == '_'
                        }) &&
                        title.len() <= 512,
                    "invalid admonition metadata"
                )
            },
            Self::TableFigure { caption, label } => {
                ensure!(
                    !caption.trim().is_empty() &&
                        caption.len() <= 512 &&
                        crate::anchor::valid(label),
                    "invalid table figure caption or label"
                )
            },
            Self::Tree { label } | Self::Surroundings { label } => {
                ensure!(
                    !label.trim().is_empty() && label.len() <= 2048,
                    "invalid diagram label"
                )
            },
            Self::Listing { filters } => {
                ensure!(
                    filters.len() <= 8 &&
                        filters.iter().all(|filter| {
                            !filter.trim().is_empty() && filter.len() <= 128
                        }),
                    "a list has at most eight filters, each a heading"
                )
            },
            Self::Table { columns } => {
                ensure!(
                    (1..=8).contains(&columns.len()) &&
                        columns.iter().all(|column| {
                            !column.title.trim().is_empty() &&
                                column.title.len() <= 128 &&
                                column.percent > 0
                        }) &&
                        columns
                            .iter()
                            .map(|column| u32::from(column.percent))
                            .sum::<u32>() ==
                            100,
                    "a table needs one to eight titled columns whose widths \
                     total 100 percent"
                )
            },
            _ => {},
        }
        Ok(value)
    }
}
#[derive(Default)]
pub struct Stack(Vec<Boundary>);
impl Stack {
    pub fn step(&mut self, value: Boundary) -> Result<Boundary> {
        if matches!(value, Boundary::End) {
            return self
                .0
                .pop()
                .ok_or_else(|| anyhow::anyhow!("unbalanced content boundary"));
        }
        ensure!(
            self.0.len() < 16,
            "content container nesting exceeds 16"
        );
        if matches!(value, Boundary::Caption) {
            ensure!(
                matches!(self.0.last(), Some(Boundary::Figure { .. })),
                "caption requires a figure"
            );
        }
        ensure!(
            matches!(value, Boundary::Cell) ==
                matches!(self.0.last(), Some(Boundary::Table { .. })),
            "table cells belong directly to a table, and tables hold only \
             cells"
        );
        if matches!(value, Boundary::Alternative { .. }) {
            ensure!(
                matches!(self.0.last(), Some(Boundary::Alternatives)),
                "alternative requires an alternatives group"
            );
        } else {
            ensure!(
                !matches!(self.0.last(), Some(Boundary::Alternatives)),
                "alternatives group requires named alternatives"
            );
        }
        self.0.push(value.clone());
        Ok(value)
    }

    /// Whether the innermost open container is a table cell.
    pub fn in_cell(&self) -> bool {
        matches!(self.0.last(), Some(Boundary::Cell))
    }

    /// Whether the innermost open container has badges.
    pub fn in_badges(&self) -> bool {
        matches!(
            self.0.last(),
            Some(
                Boundary::Badges |
                    Boundary::Relations |
                    Boundary::Surroundings { .. }
            )
        )
    }

    /// Whether code spans in the innermost open container are measures.
    pub fn in_measures(&self) -> bool {
        matches!(
            self.0.last(),
            Some(Boundary::Score | Boundary::Checks | Boundary::Listing { .. })
        )
    }

    /// Whether the innermost open container is a list with values.
    pub fn in_listing(&self) -> bool {
        matches!(self.0.last(), Some(Boundary::Listing { .. }))
    }

    /// Whether the innermost open container is an outline.
    pub fn in_outline(&self) -> bool {
        matches!(self.0.last(), Some(Boundary::Outline))
    }

    /// Whether the innermost open container is a tree.
    pub fn in_tree(&self) -> bool {
        matches!(self.0.last(), Some(Boundary::Tree { .. }))
    }

    pub fn finish(self) -> Result<()> {
        ensure!(self.0.is_empty(), "unclosed content container");
        Ok(())
    }
}

/// Retain enclosing semantic context when a publication selects a heading
/// slice.
pub struct Fragments {
    // bounded: at most 1024 boundaries in a capped Markdown body.
    markers: Vec<(usize, Boundary)>,
}
impl Fragments {
    pub fn read(body: &str) -> Result<Self> {
        use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
        let mut markers = Vec::new();
        let mut source = None;
        let mut stack = Stack::default();
        for (event, range) in
            Parser::new_ext(body, crate::markdown::options()).into_offset_iter()
        {
            match event {
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))
                    if info.as_ref() == LANGUAGE =>
                {
                    source = Some(String::new())
                },
                Event::Text(text) if source.is_some() => {
                    source.as_mut().unwrap().push_str(&text)
                },
                Event::End(TagEnd::CodeBlock) if source.is_some() => {
                    let boundary = Boundary::parse(&source.take().unwrap())?;
                    stack.step(boundary.clone())?;
                    ensure!(
                        markers.len() < 1024,
                        "too many semantic content boundaries"
                    );
                    markers.push((range.end, boundary));
                },
                _ => {},
            }
        }
        stack.finish()?;
        Ok(Self { markers })
    }

    pub fn context(
        &self,
        start: usize,
        end: usize,
    ) -> Result<(String, String)> {
        let mut stack = Stack::default();
        let mut output = String::new();
        for (_, boundary) in self
            .markers
            .iter()
            .take_while(|(offset, _)| *offset <= start)
        {
            stack.step(boundary.clone())?;
        }
        for boundary in &stack.0 {
            output.push_str(&boundary.markdown()?);
        }
        let prefix = output;
        let mut output = String::new();
        for (_, boundary) in self
            .markers
            .iter()
            .filter(|(offset, _)| *offset > start && *offset <= end)
        {
            stack.step(boundary.clone())?;
        }
        for _ in &stack.0 {
            output.push_str(&Boundary::End.markdown()?);
        }
        Ok((prefix, output))
    }
}
