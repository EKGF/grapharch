//! How much of a Markdown text a reader gets to see.
use {
    super::LANGUAGE,
    grapharch_core::limits::{PAGE_CONTENT_BYTES, PAGE_STORED_BYTES},
    std::{
        iter::Sum,
        ops::{Add, AddAssign, SubAssign},
    },
};

/// The size of Markdown text, in bytes.
///
/// A class diagram keeps the model it was drawn from beside its drawing.
/// Pages show only the drawing, so the model takes no room on them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSize {
    /// All of the text, as the knowledge graph stores it.
    pub stored: usize,
    /// The part that a page shows.
    pub shown:  usize,
}

impl TextSize {
    /// The last field of a retained [`Projection`](super::Projection). Its
    /// quotes are escaped inside every other field.
    const DRAWING: &str = "\"svg\":\"";

    /// Measure `markdown`.
    pub fn of(markdown: &str) -> Self {
        let mut hidden = 0;
        let mut lines = markdown.split('\n');
        while let Some(line) = lines.next() {
            if line.trim_start().strip_prefix("```") == Some(LANGUAGE) &&
                let Some(retained) = lines.next()
            {
                hidden += retained.find(Self::DRAWING).unwrap_or_default();
            }
        }
        Self {
            stored: markdown.len(),
            shown:  markdown.len() - hidden,
        }
    }

    /// Whether one website page has room for the text.
    pub fn fits_page(self) -> bool {
        self.shown <= PAGE_CONTENT_BYTES && self.stored <= PAGE_STORED_BYTES
    }
}

/// Text without a class diagram is shown completely.
impl From<usize> for TextSize {
    fn from(bytes: usize) -> Self { Self { stored: bytes, shown: bytes } }
}

impl AddAssign for TextSize {
    fn add_assign(&mut self, other: Self) {
        self.stored += other.stored;
        self.shown += other.shown;
    }
}

impl Add for TextSize {
    type Output = Self;

    fn add(mut self, other: Self) -> Self {
        self += other;
        self
    }
}

impl SubAssign for TextSize {
    fn sub_assign(&mut self, other: Self) {
        self.stored -= other.stored;
        self.shown -= other.shown;
    }
}

impl Sum for TextSize {
    fn sum<I: Iterator<Item = Self>>(sizes: I) -> Self {
        sizes.fold(Self::default(), Add::add)
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{Diagram, Node, NodeKind, Projection},
    };

    #[test]
    fn a_class_diagram_counts_as_its_drawing() {
        // A label that looks like the field of the drawing.
        let label = "Berth \"svg\":\"";
        let projection = Projection::generate(Diagram {
            focus:   Node {
                id:       "https://example.org/harbour#Berth".into(),
                label:    label.into(),
                kind:     NodeKind::Class,
                link:     None,
                imported: false,
                datatype: false,
                from:     None,
            },
            edges:   Vec::new(),
            shapes:  Vec::new(),
            axioms:  Vec::new(),
            limited: false,
            context: Default::default(),
        })
        .unwrap();
        let retained = serde_json::to_string(&projection).unwrap();
        let drawing = TextSize::DRAWING.len() +
            serde_json::to_string(&projection.svg).unwrap().len() -
            1 +
            "}".len();
        let before = "## Berth\n\nA place for a ship.\n\n";
        let after = "\n| a | b |\n";
        let text = format!("{before}```{LANGUAGE}\n{retained}\n```\n{after}");
        let size = TextSize::of(&text);
        assert_eq!(size.stored, text.len());
        assert_eq!(
            size.shown,
            text.len() - (retained.len() - drawing)
        );
        assert!(size.shown < size.stored);
    }

    #[test]
    fn a_page_has_room_for_what_it_shows_and_stores() {
        let page = TextSize {
            stored: PAGE_STORED_BYTES,
            shown:  PAGE_CONTENT_BYTES,
        };
        assert!(page.fits_page());
        for more in [1.into(), TextSize { stored: 1, shown: 0 }] {
            assert!(!(page + more).fits_page(), "{more:?}");
        }
    }

    #[test]
    fn other_text_is_shown_completely() {
        for text in [
            "",
            "Berth\n",
            "```json\n{\"svg\":\"<svg/>\"}\n```\n",
            "```grapharch-class-diagram",
        ] {
            assert_eq!(TextSize::of(text), text.len().into(), "{text}");
        }
    }
}
