use {
    crate::publication::collect::page::slug,
    anyhow::Result,
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    regex::Regex,
    std::collections::HashMap,
};

pub(in crate::publication::render::website) struct Heading {
    pub title:  String,
    pub anchor: String,
    pub level:  usize,
}
/// Select the heading syntax of a publication's source.
pub(in crate::publication::render::website) enum HeadingRule {
    Github(Regex),
    MkDocs,
}

impl HeadingRule {
    pub(in crate::publication::render::website) fn github() -> Result<Self> {
        // Categories removed by github-slugger, excluding alphabetic
        // characters, ASCII space and ASCII hyphen.
        Ok(Self::Github(Regex::new(
            r"[\p{No}\p{Pe}\p{Pf}\p{Pi}\p{Ps}\p{Po}\p{Pd}\p{S}\p{Cc}\p{Co}\p{Cf}\p{Cn}\p{Z}--[\p{Alphabetic} \x2D]]",
        )?))
    }

    fn base(&self, title: &str) -> String {
        match self {
            Self::Github(remove) => {
                remove
                    .replace_all(&title.to_lowercase(), "")
                    .replace(' ', "-")
            },
            Self::MkDocs => slug(title),
        }
    }
}

#[derive(Default)]
pub(in crate::publication::render::website) struct HeadingIds {
    // bounded: one entry per heading of a capped website page.
    used: HashMap<String, usize>,
}

impl HeadingIds {
    fn next(&mut self, base: String) -> String {
        let mut anchor = base.clone();
        while self.used.contains_key(&anchor) {
            let count = self.used.get_mut(&base).expect("base occupied");
            *count += 1;
            anchor = format!("{base}-{count}");
        }
        self.used.insert(anchor.clone(), 0);
        anchor
    }
}

pub(in crate::publication::render::website) fn headings(
    body: &str,
    rule: &HeadingRule,
    ids: &mut HeadingIds,
) -> Vec<Heading> {
    let events: Vec<_> =
        Parser::new_ext(body, crate::publication::markdown::options())
            .collect();
    index(&events, rule, ids)
}

pub(super) fn index(
    events: &[Event<'_>],
    rule: &HeadingRule,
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
            let anchor = ids.next(rule.base(&title));
            headings.push(Heading { title, anchor, level: *level as usize });
        }
    }
    headings
}
