//! Static routes for the single inline tab group on an authored page.
use {
    crate::publication::core::content_blocks::{
        Boundary,
        LANGUAGE,
        tab_slug,
        valid_tab_slug,
    },
    anyhow::{Result, ensure},
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd},
    scraper::{Html, Selector},
};

/// A tab's title-derived anchor and the segment at which it is published.
pub(super) struct Link {
    pub(super) anchor: String,
    pub(super) slug:   String,
}

pub(super) fn links(body: &str) -> Result<Vec<Link>> {
    let mut tabs = Vec::new(); // bounded: at most 32 panels per authored page.
    let mut groups = 0;
    let mut events = Parser::new_ext(
        body,
        crate::publication::core::markdown::options(),
    );
    while let Some(event) = events.next() {
        let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = event
        else {
            continue;
        };
        let mut contents = String::new();
        for event in events.by_ref() {
            match event {
                Event::End(TagEnd::CodeBlock) => break,
                Event::Text(text) if info.as_ref() == LANGUAGE => {
                    contents.push_str(&text)
                },
                _ => {},
            }
        }
        if info.as_ref() != LANGUAGE {
            continue;
        }
        match Boundary::parse(&contents)? {
            Boundary::Alternatives => groups += 1,
            Boundary::Alternative { title, slug } => {
                let anchor = tab_slug(&title);
                let slug = slug.unwrap_or_else(|| anchor.clone());
                ensure!(tabs.len() < 32, "a page exceeds 32 inline tabs");
                tabs.push(Link { anchor, slug });
            },
            _ => {},
        }
    }
    ensure!(
        groups <= 1,
        "a website page can contain only one inline tab group"
    );
    Ok(tabs)
}

pub(super) fn slugs(html: &str) -> Result<Vec<String>> {
    if !html.contains("<section class=\"ga-tabs\">") {
        return Ok(Vec::new());
    }
    let document = Html::parse_fragment(html);
    let groups = Selector::parse(".ga-tabs").expect("fixed tab group selector");
    ensure!(
        document.select(&groups).count() == 1,
        "a website page can contain only one inline tab group"
    );
    let panels =
        Selector::parse(".ga-tabs > .ga-tab").expect("fixed panel selector");
    let mut slugs = Vec::new(); // bounded: at most 32 panels per authored page.
    for panel in document.select(&panels) {
        ensure!(slugs.len() < 32, "a page exceeds 32 inline tabs");
        let slug = panel
            .value()
            .attr("data-slug")
            .ok_or_else(|| anyhow::anyhow!("content tab has no slug"))?;
        ensure!(
            valid_tab_slug(slug),
            "invalid content tab slug {slug:?}"
        );
        ensure!(
            !slugs.iter().any(|previous| previous == slug),
            "duplicate content tab slug {slug:?}"
        );
        slugs.push(slug.to_owned());
    }
    ensure!(!slugs.is_empty(), "inline tab group has no tabs");
    Ok(slugs)
}

#[cfg(test)]
mod tests {
    use super::slugs;

    #[test]
    fn rejects_multiple_groups_and_duplicate_slugs() {
        let group = r#"<section class="ga-tabs"><section class="ga-tab" data-slug="one"></section></section>"#;
        assert_eq!(slugs(group).unwrap(), ["one"]);
        assert!(slugs(&format!("{group}{group}")).is_err());
        let duplicate = group.replace(
            "</section></section>",
            r#"</section><section class="ga-tab" data-slug="one"></section></section>"#,
        );
        assert!(slugs(&duplicate).is_err());
    }
}
