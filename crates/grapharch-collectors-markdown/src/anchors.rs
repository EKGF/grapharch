//! Normalize exact empty source anchors into retained semantic destinations.
use {
    anyhow::Result,
    grapharch_core::markdown::heading_ids::{HeadingIds, HeadingRule},
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    regex::Regex,
    std::{collections::HashSet, sync::LazyLock},
};

/// The opening tag of an empty source anchor.
static ANCHOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^<(span|a) id="([A-Za-z0-9_.:-]{1,128})">$"#)
        .expect("valid pattern")
});
pub fn normalize(body: &str) -> Result<String> {
    let events: Vec<_> =
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
            .collect(); // bounded: caller's 1 MiB source.
    let mut result = body.to_owned();
    for pair in events.windows(2).rev() {
        if let (Event::InlineHtml(open), Event::InlineHtml(close)) =
            (&pair[0].0, &pair[1].0) &&
            let Some(capture) = ANCHOR.captures(open) &&
            close.as_ref() == format!("</{}>", &capture[1])
        {
            result.replace_range(
                pair[0].1.start..pair[1].1.end,
                &format!(
                    "[]({}{})",
                    grapharch_core::anchor::PREFIX,
                    &capture[2]
                ),
            );
        }
    }
    grapharch_core::anchor::labels(&result)?;
    Ok(result)
}

/// `body` without the explicit anchors that a heading or an earlier explicit
/// anchor already has. Links to them lead to the first one.
pub fn distinct(body: &str) -> String {
    let events: Vec<_> =
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
            .collect(); // bounded: caller's 1 MiB source.
    let mut taken = HashSet::new(); // bounded: the headings and anchors.
    for rule in [HeadingRule::Github, HeadingRule::Collapsed] {
        let mut ids = HeadingIds::default();
        let mut title: Option<String> = None;
        for (event, _) in &events {
            match event {
                Event::Start(Tag::Heading { .. }) => {
                    title = Some(String::new());
                },
                Event::End(TagEnd::Heading(_)) => {
                    if let Some(title) = title.take() {
                        taken.insert(ids.next(&title, rule));
                    }
                },
                Event::Text(text) | Event::Code(text) => {
                    if let Some(title) = &mut title {
                        title.push_str(text);
                    }
                },
                _ => {},
            }
        }
    }
    let mut result = String::with_capacity(body.len());
    let mut copied = 0;
    for (event, range) in &events {
        if let Event::Start(Tag::Link { dest_url, .. }) = event &&
            let Some(label) = grapharch_core::anchor::label(dest_url) &&
            !taken.insert(label.to_owned())
        {
            result.push_str(&body[copied..range.start]);
            copied = range.end;
        }
    }
    result.push_str(&body[copied..]);
    result
}

#[cfg(test)]
mod tests {
    use super::{distinct, normalize};

    #[test]
    fn a_heading_and_the_first_anchor_keep_their_name() {
        let anchor = |label: &str| format!("[](urn:grapharch:anchor:{label})");
        let body = format!(
            "{}Quay\n\n## North `side`\n\n{}{}é\n\n```\n{}\n```\n",
            anchor("north-side"),
            anchor("B-7"),
            anchor("B-7"),
            anchor("B-7"),
        );
        assert_eq!(
            distinct(&body),
            format!(
                "Quay\n\n## North `side`\n\n{}é\n\n```\n{}\n```\n",
                anchor("B-7"),
                anchor("B-7")
            )
        );
    }

    #[test]
    fn anchors_preserve_literal_examples_and_reject_active_html() {
        let fenced = "```html\n<span id=\"example\"></span>\n```\n";
        assert_eq!(normalize(fenced).unwrap(), fenced);
        for source in [
            "<span id=\"safe\" onclick=\"bad()\"></span>",
            "<span id=\"safe\">Visible text</span>",
            "<a href=\"https://example.org\" id=\"safe\"></a>",
        ] {
            assert_eq!(
                normalize(source).unwrap(),
                source,
                "unsupported HTML must remain rejected by the source guard"
            );
        }
        assert_eq!(
            normalize("<a id=\"existing-target\"></a>").unwrap(),
            "[](urn:grapharch:anchor:existing-target)"
        );
        assert!(normalize("[nonempty](urn:grapharch:anchor:example)").is_err());
    }
}
