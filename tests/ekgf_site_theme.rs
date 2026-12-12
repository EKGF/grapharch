//! The EKGF site theme: the ekgf.org website on the Repository shell, with
//! the EKGF identity in its one header row, and the testimonial and closing
//! section presentations it styles.
use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
    std::path::PathBuf,
};

const DEFINITIONS: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "EKGF"; ga:repository <https://github.com/EKGF/example>; ga:target <urn:target> .
<urn:scope> a ga:Scope .
<urn:profile> a ga:Profile; ga:theme ga:EkgfSiteTheme .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" .
"#;

const PAGE: &str = r#"---
title: Home
permalink: /
grapharch:
  hero: landing
  feature_sections: [resources]
  testimonial_sections: [testimonials]
  closing_sections: [what-is-it]
  card_icons:
    maturity: {name: trending-up, tone: primary}
    principles: {name: lightbulb, tone: primary}
    second-person: {name: sparkles, tone: accent}
---
# Enterprise Knowledge Graph

The lead.

[Explore](https://example.org/method/) [Join](https://example.org/join/)

## Resources

What there is.

### [Maturity](https://example.org/maturity/)

Assess.

### [Principles](https://example.org/principles/)

Guide.

## Testimonials

What people say.

### First person

> “A quotation.”

FOUNDER

### Second person

> “Another quotation.”

MEMBER

## What is it

The closing statement.
"#;

struct Site {
    _output: tempfile::TempDir,
    root:    PathBuf,
    html:    String,
}

async fn publish(page: &str) -> Result<Site> {
    let input = tempfile::tempdir()?;
    let definitions = input.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, DEFINITIONS.as_ref()).await?;
    async_fs_io::write_bytes(input.path().join("index.md"), page.as_ref())
        .await?;
    let collected = website::collect(
        input.path(),
        &definitions,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let export = tempfile::tempdir()?;
    collected
        .dataset
        .export(export.path().join("kg.nq"))
        .await?;
    input.close()?;
    let restored = Dataset::memory()?;
    restored.import(export.path().join("kg.nq")).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&collected.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    Ok(Site { root: publication.directory, _output: output, html })
}

fn count(html: &str, selector: &str) -> usize {
    scraper::Html::parse_document(html)
        .select(&scraper::Selector::parse(selector).unwrap())
        .count()
}

#[tokio::test]
async fn the_ekgf_site_keeps_its_identity_in_one_header_row() -> Result<()> {
    let site = publish(PAGE).await?;
    let html = &site.html;
    assert!(html.contains(
        "content=\"https://ekgf.org/ontology/grapharch#EkgfSiteTheme\""
    ));
    assert_eq!(count(html, "body.theme-repository.ekgf-site"), 1);
    // The brand replaces the wordmark; the OMG mark follows the controls;
    // no separate identity row.
    assert_eq!(
        count(
            html,
            ".repository-topbar > a.brand-identity > img + span"
        ),
        1
    );
    assert_eq!(
        count(html, ".repository-topbar > .repository-wordmark"),
        0
    );
    assert_eq!(
        count(
            html,
            ".repository-controls .identity-marks a.identity-mark img"
        ),
        1
    );
    assert_eq!(count(html, ".repository-identity-row"), 0);
    // The EKGF footer.
    assert!(html.contains("Enterprise Knowledge Graph Forum (EKGF)"));
    // The skin's stylesheet, font and licenses.
    let style = tokio::fs::read_to_string(site.root.join("style.css")).await?;
    for rule in [
        "body.ekgf-site",
        "#ff6f00",
        "linear-gradient(135deg,#303f9f",
        ".project-section-testimonials",
        ".project-section-closing",
        ".ekgf-quadrants",
    ] {
        assert!(style.contains(rule), "{rule}");
    }
    for asset in [
        "brand/roboto.ttf",
        "brand/OFL.txt",
        "brand/NOTICE.txt",
        "brand/LUCIDE-LICENSE.txt",
    ] {
        assert!(site.root.join(asset).is_file(), "{asset}");
    }
    let marks = count(html, "header img[src^=\"brand/mark-\"]");
    assert_eq!(marks, 2);
    Ok(())
}

#[tokio::test]
async fn testimonial_and_closing_sections_and_new_card_icons() -> Result<()> {
    let site = publish(PAGE).await?;
    let html = &site.html;
    assert_eq!(count(html, ".project-hero-landing"), 1);
    assert_eq!(
        count(
            html,
            "section.project-section-features .project-card"
        ),
        2
    );
    assert!(
        html.contains("d=\"m22 7-8.5 8.5-5-5L2 17\""),
        "trending-up"
    );
    assert!(html.contains("d=\"M9 18h6\""), "lightbulb");
    // Every testimonial card opens with a quotation mark, unless its card
    // presentation names another icon.
    assert_eq!(
        count(
            html,
            "section.project-section-testimonials .project-card"
        ),
        2
    );
    assert_eq!(
        count(
            html,
            ".project-section-testimonials .project-card > \
             .project-card-icon-primary:first-child svg"
        ),
        1
    );
    assert_eq!(
        count(
            html,
            ".project-section-testimonials .project-card > \
             .project-card-icon-accent:first-child"
        ),
        1
    );
    assert_eq!(
        count(html, ".project-section-testimonials blockquote"),
        2
    );
    assert_eq!(
        count(
            html,
            "section.project-section-closing h2#what-is-it"
        ),
        1
    );
    Ok(())
}

#[tokio::test]
async fn a_testimonial_section_takes_no_other_presentation() -> Result<()> {
    let error = publish(&PAGE.replace(
        "closing_sections: [what-is-it]",
        "closing_sections: [testimonials]",
    ))
    .await
    .err()
    .expect("conflicting presentations");
    assert!(
        format!("{error:#}")
            .contains("section testimonials has conflicting presentations"),
        "{error:#}"
    );
    Ok(())
}
