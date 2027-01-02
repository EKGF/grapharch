//! `:smile:`: the names that GitHub gives to emoji.
use {
    super::{page::Edit, prose::Prose},
    grapharch_core::markdown::{
        elements::Element,
        heading_ids::{HeadingIds, HeadingRule},
    },
};

pub(super) struct Emojis;

impl Emojis {
    /// The longest name.
    const LONGEST: usize = 64;

    pub(super) fn edits(prose: &Prose<'_>) -> Vec<Edit> {
        let mut edits = Vec::new(); // bounded: one page.
        for run in &prose.runs {
            let text = prose.text(run);
            let mut from = 0;
            while let Some(found) = text[from..].find(':') {
                let at = from + found;
                from = at + 1;
                let start = run.range.start + at;
                if prose.before(start).is_some_and(|ch| {
                    ch.is_alphanumeric() || matches!(ch, ':' | '\\' | '/')
                }) {
                    continue;
                }
                let Some(length) = text[from..].find(':') else {
                    break;
                };
                let name = &text[from..from + length];
                let end = start + length + 2;
                if name.is_empty() ||
                    name.len() > Self::LONGEST ||
                    prose
                        .after(end)
                        .is_some_and(|ch| ch.is_alphanumeric() || ch == ':')
                {
                    continue;
                }
                if let Some(emoji) = emojis::get_by_shortcode(name) {
                    let element = Element::Emoji(name.to_owned());
                    edits.push(Edit::new(
                        start..end,
                        element.markdown(emoji.as_str()),
                    ));
                    from += length + 1;
                }
            }
        }
        let anchors = Self::anchors(prose, &edits);
        edits.extend(anchors);
        edits
    }

    /// Anchors that keep links to a heading right: tools name `# :tada: New`
    /// after the name of its emoji, `tada-new`.
    fn anchors(prose: &Prose<'_>, edits: &[Edit]) -> Vec<Edit> {
        let mut anchors = Vec::new(); // bounded: the headings of one page.
        for title in &prose.titles {
            let within = |range: &std::ops::Range<usize>| {
                title.start <= range.start && range.end <= title.end
            };
            if !edits.iter().any(|edit| within(&edit.range)) {
                continue;
            }
            let Some(end) = prose
                .runs
                .iter()
                .filter(|run| within(&run.range))
                .map(|run| run.range.end)
                .max()
            else {
                continue;
            };
            let words = super::headings::words(&prose.source[title.clone()]);
            let name = HeadingIds::default().next(&words, HeadingRule::Github);
            if grapharch_core::anchor::label(&format!(
                "{}{name}",
                grapharch_core::anchor::PREFIX
            ))
            .is_some()
            {
                anchors.push(Edit::new(
                    end..end,
                    super::headings::anchor(&name),
                ));
            }
        }
        anchors
    }
}
