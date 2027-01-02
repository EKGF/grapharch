//! Marks on both sides of a text: `==marked==`, `^^added^^` and, when asked,
//! `++added++`.
use {
    super::{MarkdownNotation, page::Edit, prose::Prose},
    grapharch_core::markdown::elements::Element,
    std::collections::BTreeMap,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Marked,
    Added,
    AddedPlus,
}

impl Mark {
    pub(super) const ALL: [Self; 3] =
        [Self::Marked, Self::Added, Self::AddedPlus];

    const fn sign(self) -> &'static str {
        match self {
            Self::Marked => "==",
            Self::Added => "^^",
            Self::AddedPlus => "++",
        }
    }

    pub(super) fn counts_in(self, notation: MarkdownNotation) -> bool {
        self != Self::AddedPlus || notation == MarkdownNotation::All
    }

    const fn element(self) -> Element {
        match self {
            Self::Marked => Element::Marked,
            Self::Added | Self::AddedPlus => Element::Added,
        }
    }
}

pub(super) struct Marks;

impl Marks {
    pub(super) fn edits(prose: &Prose<'_>, mark: Mark) -> Vec<Edit> {
        let sign = mark.sign();
        let same = sign.chars().next();
        let mut edits = Vec::new(); // bounded: one page.
        // The last sign that can start a mark, by what is around it.
        let mut open: BTreeMap<(usize, usize), usize> = BTreeMap::new(); // bounded: as above.
        for run in &prose.runs {
            let text = prose.text(run);
            let mut from = 0;
            while let Some(found) = text[from..].find(sign) {
                let at = from + found;
                let width = text[at..]
                    .chars()
                    .take_while(|ch| Some(*ch) == same)
                    .count();
                from = at + width;
                let start = run.range.start + at;
                let (before, after) =
                    (prose.before(start), prose.after(start + width));
                if width != 2 || before == Some('\\') || before == same {
                    continue;
                }
                let place = (run.leaf, run.inside);
                let closes = before.is_some_and(|ch| !ch.is_whitespace()) &&
                    Self::ends(after);
                if closes && let Some(opened) = open.remove(&place) {
                    let element = mark.element().markdown("|");
                    if let Some((tag, end)) = element.split_once('|') {
                        edits.push(Edit::new(opened..opened + 2, tag));
                        edits.push(Edit::new(start..start + 2, end));
                    }
                } else if Self::starts(before) &&
                    after.is_some_and(|ch| {
                        !ch.is_whitespace() && !matches!(ch, '>' | '<' | '=')
                    })
                {
                    open.insert(place, start);
                }
            }
        }
        edits
    }

    /// Whether a mark can start after `before`. After a letter or a quote it
    /// is a comparison, or the datatype of an RDF literal.
    pub(super) fn starts(before: Option<char>) -> bool {
        before.is_none_or(|ch| {
            ch.is_whitespace() ||
                matches!(
                    ch,
                    '(' | '[' |
                        '*' |
                        '_' |
                        '~' |
                        '-' |
                        '–' |
                        '—' |
                        '/' |
                        '|' |
                        '“' |
                        '‘' |
                        '«'
                )
        })
    }

    /// Whether a mark can end before `after`.
    pub(super) fn ends(after: Option<char>) -> bool {
        after.is_none_or(|ch| {
            !ch.is_alphanumeric() && !matches!(ch, '<' | '>' | '=' | '"' | '\'')
        })
    }
}
