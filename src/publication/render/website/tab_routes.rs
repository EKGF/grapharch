//! Static routes for the single inline tab group on an authored page.
use {
    crate::publication::content_blocks::valid_tab_slug,
    anyhow::{Result, ensure},
    scraper::{Html, Selector},
};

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
