use {
    crate::publication::core::markdown::heading_ids::{
        HeadingIds,
        HeadingRule,
    },
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
};

pub(in crate::publication::renderers::engine::website) struct Heading {
    pub title:  String,
    pub anchor: String,
    pub level:  usize,
}
pub(in crate::publication::renderers::engine::website) fn headings(
    body: &str,
    rule: HeadingRule,
    ids: &mut HeadingIds,
) -> Vec<Heading> {
    let events: Vec<_> = Parser::new_ext(
        body,
        crate::publication::core::markdown::options(),
    )
    .collect();
    index(&events, rule, ids)
}

pub(super) fn index(
    events: &[Event<'_>],
    rule: HeadingRule,
    ids: &mut HeadingIds,
) -> Vec<Heading> {
    let mut headings = Vec::new();
    for (i, event) in events.iter().enumerate() {
        if let Event::Start(Tag::Heading { level, .. }) = event {
            let mut title = String::new();
            for event in &events[i + 1..] {
                match event {
                    Event::End(TagEnd::Heading(_)) => break,
                    Event::Text(text) | Event::Code(text) => {
                        title.push_str(text)
                    },
                    _ => {},
                }
            }
            let anchor = ids.next(&title, rule);
            headings.push(Heading { title, anchor, level: *level as usize });
        }
    }
    headings
}
