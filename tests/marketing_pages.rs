//! Marketing pages: the full-width page frame, explicit section styles
//! (columns, list markers, lead and prose arrangements, card actions,
//! surfaces, link markers, heading display, captions, half-width sections and
//! plain cards), level-four icon headings, external redirects and
//! the EKGF site theme's header, title and footer.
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
<urn:profile> a ga:Profile; ga:theme ga:EkgfSiteTheme ;
    ga:headerSourceLink <https://github.com/EKGF> ;
    ga:externalRedirect <urn:redirect:method> .
<urn:redirect:method> ga:redirectRoute "method" ; ga:url "https://method.ekgf.org" .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" .
"#;

const HOME: &str = "---\ntitle: Home\npermalink: /\n---\n# Home\n\nWelcome.\n";

const ABOUT: &str = r#"---
title: About
grapharch:
  frame: marketing
  section_styles:
    about-ekgf: {columns: 2, lists: plain, card_actions: links, intro: narrow}
    what-we-do: {arrangement: prose}
    resources: {columns: 3, card_links: marked}
    contact: {arrangement: lead, card_actions: buttons}
    docs: {surface: accent}
    get-involved: {surface: muted}
    the-diagram: {heading: hidden, text: caption}
    why-quadrants: {width: half, lists: terms}
    at-the-center: {width: half}
    how-to-use-it: {columns: 2, heading: centered, surface: rule, cards: plain}
  card_icons:
    our-mission: {name: target, tone: accent}
    email: {name: mail, tone: primary}
---
# About EKGF

The lead.

More introduction.

### Community track

Its description.

[Listing](https://example.org/listing/)

- One
- Two

### Our Mission

Ours.

## What We Do

### 1. Growth

Prose under a level-three heading.

## Resources

### [Method](https://example.org/method/)

The method.

## Contact

### Send us a message

[Write to us](mailto:contact@example.org)

### Contact Info

#### Email

[contact@example.org](mailto:contact@example.org)

### Docs

Browse.

## Get Involved

Join.

[Contact Us](../index.md)
[GitHub](https://github.com/EKGF)

## The diagram

A figure.

A caption with [a link](https://example.org/).

## Why quadrants

- **How** do we build it?
- **What** can we reuse?

## At the center

Its prose.

## How to use it

### Start here

The first step.

### Keep going

The next step.
"#;

struct Site {
    _output: tempfile::TempDir,
    root:    PathBuf,
}

impl Site {
    async fn page(&self, route: &str) -> Result<String> {
        Ok(
            tokio::fs::read_to_string(self.root.join(route).join("index.html"))
                .await?,
        )
    }
}

async fn publish(definitions: &str, about: &str) -> Result<Site> {
    let input = tempfile::tempdir()?;
    let path = input.path().join("project.ttl");
    async_fs_io::write_bytes(&path, definitions.as_ref()).await?;
    async_fs_io::write_bytes(input.path().join("index.md"), HOME.as_ref())
        .await?;
    async_fs_io::ensure_dir(input.path().join("about")).await?;
    async_fs_io::write_bytes(
        input.path().join("about/index.md"),
        about.as_ref(),
    )
    .await?;
    let collected = website::collect(
        input.path(),
        &path,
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
    Ok(Site { root: publication.directory, _output: output })
}

fn count(html: &str, selector: &str) -> usize {
    scraper::Html::parse_document(html)
        .select(&scraper::Selector::parse(selector).unwrap())
        .count()
}

#[tokio::test]
async fn a_marketing_page_omits_the_generated_regions() -> Result<()> {
    let site = publish(DEFINITIONS, ABOUT).await?;
    let html = site.page("about").await?;
    assert_eq!(
        count(&html, "body[data-page-frame=\"marketing\"]"),
        1
    );
    assert_eq!(count(&html, "[data-sidebar-hidden]"), 1);
    assert_eq!(count(&html, "nav.breadcrumbs"), 0);
    assert_eq!(count(&html, ".page-neighbors"), 0);
    assert!(
        !html.contains("datetime="),
        "page dates are hidden"
    );
    // The ordinary home page keeps the documentation frame.
    let home = site.page("").await?;
    assert_eq!(count(&home, "body[data-page-frame]"), 0);
    Ok(())
}

#[tokio::test]
async fn section_styles_arrange_cards_and_panels() -> Result<()> {
    let site = publish(DEFINITIONS, ABOUT).await?;
    let html = site.page("about").await?;
    assert_eq!(
        count(
            &html,
            "section.project-columns-2.project-lists-plain.project-card-links.\
             project-intro-narrow .project-card"
        ),
        2
    );
    // A prose section keeps its level-three heading out of any card.
    assert_eq!(
        count(
            &html,
            "section.project-section-prose > .project-container > h3"
        ),
        1
    );
    assert_eq!(
        count(
            &html,
            "section.project-section-prose .project-card"
        ),
        0
    );
    // Marked links end a linked card with the link's icon.
    assert_eq!(
        count(
            &html,
            "section.project-columns-3 .project-card-linked > \
             .project-card-arrow svg"
        ),
        1
    );
    // A lead section puts its later cards in one aside; a card style gives
    // that card its surface.
    assert_eq!(
        count(
            &html,
            "section.project-section-lead.project-card-buttons > \
             .project-container > .project-card + .project-section-aside > \
             .project-card"
        ),
        2
    );
    assert_eq!(
        count(
            &html,
            ".project-section-aside > .project-card.project-surface-accent"
        ),
        1
    );
    // A level-four heading with a card icon leads with the icon.
    assert_eq!(
        count(
            &html,
            ".project-subheading > .project-card-icon-primary + h4#email"
        ),
        1
    );
    assert_eq!(
        count(
            &html,
            "section.project-surface-muted .project-section-actions a"
        ),
        2
    );
    assert!(
        html.contains("d=\"m22 7-8.991 5.727"),
        "mail icon"
    );
    Ok(())
}

#[tokio::test]
async fn section_styles_set_headings_captions_widths_and_plain_cards()
-> Result<()> {
    let site = publish(DEFINITIONS, ABOUT).await?;
    let html = site.page("about").await?;
    assert_eq!(
        count(
            &html,
            "section.project-heading-hidden.project-prose-caption > \
             .project-container > h2#the-diagram"
        ),
        1
    );
    assert_eq!(
        count(
            &html,
            "section.project-width-half.project-lists-terms li > strong"
        ),
        2
    );
    assert_eq!(count(&html, "section.project-width-half"), 2);
    assert_eq!(
        count(
            &html,
            "section.project-columns-2.project-heading-centered.\
             project-surface-rule.project-cards-plain .project-card"
        ),
        2
    );
    Ok(())
}

#[tokio::test]
async fn the_ekgf_site_header_title_and_footer() -> Result<()> {
    let site = publish(DEFINITIONS, ABOUT).await?;
    let html = site.page("about").await?;
    assert!(
        html.contains("<title>About | EKGF</title>"),
        "title"
    );
    assert_eq!(
        count(&html, ".repository-controls .color-scheme-toggle"),
        1
    );
    assert_eq!(
        count(&html, "script[data-color-scheme-controller]"),
        1
    );
    assert_eq!(
        count(&html, ".repository-controls .source-link"),
        1
    );
    // The declared header source link replaces the repository.
    assert_eq!(
        count(
            &html,
            ".repository-controls a.source-link[href=\"https://github.com/EKGF\"]"
        ),
        1
    );
    // The header draws GitHub with the outline mark of the ekgf.org header.
    assert_eq!(
        count(
            &html,
            ".repository-controls .source-link \
             svg[fill=\"none\"][stroke=\"currentColor\"]"
        ),
        1
    );
    assert_eq!(count(&html, ".site-pdf"), 0);
    assert_eq!(
        count(
            &html,
            ".repository-controls \
             button.navigation-menu-toggle[aria-expanded=\"false\"]"
        ),
        1
    );
    let footer = scraper::Html::parse_document(&html);
    let footer = footer
        .select(&scraper::Selector::parse("footer.site-footer").unwrap())
        .next()
        .expect("site footer")
        .html();
    assert!(
        footer.contains("Generated by"),
        "the GraphArch credit ends every footer"
    );
    assert_eq!(
        footer.matches("site-footer-social-link").count(),
        3
    );
    assert!(footer.contains("CC BY-SA 4.0"));
    assert!(
        footer.contains(
            "Copyright © 2026 EDMCouncil Inc., d/b/a Enterprise Data \
             Management Association (&quot;EDMA&quot;)"
        ) || footer.contains(
            "Copyright © 2026 EDMCouncil Inc., d/b/a Enterprise Data \
             Management Association (\"EDMA\")"
        )
    );
    assert_eq!(
        count(
            &footer,
            ".site-footer-group a .site-footer-icon svg"
        ),
        1,
        "the GitHub resource link keeps its icon"
    );
    Ok(())
}

#[tokio::test]
async fn an_external_redirect_sends_its_route_away() -> Result<()> {
    let site = publish(DEFINITIONS, ABOUT).await?;
    let html = site.page("method").await?;
    assert!(html.contains(
        "<link rel=\"canonical\" href=\"https://method.ekgf.org/\">"
    ));
    assert!(html.contains("content=\"1;url=https://method.ekgf.org/\""));
    Ok(())
}

#[tokio::test]
async fn an_external_redirect_cannot_replace_a_page() -> Result<()> {
    let error = publish(
        &DEFINITIONS.replace("\"method\"", "\"about\""),
        ABOUT,
    )
    .await
    .err()
    .expect("collision");
    assert!(
        format!("{error:#}").contains("external redirect collides"),
        "{error:#}"
    );
    Ok(())
}

#[tokio::test]
async fn an_unsupported_section_style_fails() -> Result<()> {
    let error = publish(
        DEFINITIONS,
        &ABOUT.replace("{columns: 3, card_links: marked}", "{columns: 7}"),
    )
    .await
    .err()
    .expect("invalid columns");
    assert!(
        format!("{error:#}").contains("section columns must be 1–4"),
        "{error:#}"
    );
    Ok(())
}

#[tokio::test]
async fn an_unsupported_heading_display_fails() -> Result<()> {
    let error = publish(
        DEFINITIONS,
        &ABOUT.replace(
            "{heading: hidden, text: caption}",
            "{heading: loud}",
        ),
    )
    .await
    .err()
    .expect("invalid heading display");
    assert!(
        format!("{error:#}")
            .contains("unsupported section heading display loud"),
        "{error:#}"
    );
    Ok(())
}
