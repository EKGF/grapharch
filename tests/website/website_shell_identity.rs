//! The website header shell is generic: organization identity, header links
//! and identity marks come from RDF on the profile or its themes, and a
//! header without them keeps title, sections and controls on one row.
use {
    anyhow::Result,
    base64::{Engine, engine::general_purpose::STANDARD},
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    std::path::PathBuf,
};

const MARK: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 \
                    10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\" \
                    fill=\"#a30\"/></svg>";

fn definitions(profile: &str) -> String {
    format!(
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Records"; ga:target <urn:target>; ga:repository <https://github.com/example-org/records> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" .
<urn:profile> a ga:Profile; ga:theme ga:ReaderTheme; ga:layout "documentation"; ga:navigation <urn:primary> {profile} .
<urn:primary> a ga:Navigation; dct:title "Sections"; ga:navigationRegion "primary"; ga:navigationEntry <urn:home-entry> .
<urn:home-entry> a ga:NavigationEntry; ga:order 1; dct:title "Overview"; ga:page <urn:home> .
<urn:brand> a ga:BrandMark; dct:title "Example Org"; ga:wordmark "Example"; ga:url "https://example.org/"; ga:image "data:image/svg+xml;base64,{mark}" .
<urn:umbrella> a ga:BrandMark; dct:title "Umbrella Body"; ga:url "https://umbrella.example/"; ga:order 1; ga:image "https://umbrella.example/logo.svg" .
<urn:about> dct:title "About"; ga:url "https://example.org/about/"; ga:order 1 .
"#,
        mark = STANDARD.encode(MARK)
    )
}

async fn publish(profile: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    publish_defined(&definitions(profile)).await
}

/// The website with a theme `<urn:theme>` based on `base`.
async fn publish_as(
    base: &str,
    profile: &str,
) -> Result<(tempfile::TempDir, PathBuf)> {
    let text = definitions(profile).replace(
        "ga:theme ga:ReaderTheme; ga:layout \"documentation\"; ga:navigation \
         <urn:primary>",
        "ga:theme <urn:theme>",
    );
    publish_defined(&format!(
        "{text}<urn:theme> a ga:Theme; ga:baseTheme ga:{base} .\n"
    ))
    .await
}

async fn publish_defined(
    definitions: &str,
) -> Result<(tempfile::TempDir, PathBuf)> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    async_fs_io::write_bytes(&path, definitions.as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Overview\npermalink: /\ngrapharch:\n  subject: \
          urn:home\n---\n# Records\n\nHome.\n")
            .as_ref(),
    )
    .await?;
    let collected = website::collect(
        source.path(),
        &path,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("kg.nq");
    collected.dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&collected.plan, &output.path().join("output"))
        .await?
    else {
        panic!("publication expected")
    };
    let directory = publication.directory.clone();
    Ok((output, directory))
}

fn select(html: &str, selector: &str) -> Vec<String> {
    let document = scraper::Html::parse_document(html);
    document
        .select(&scraper::Selector::parse(selector).unwrap())
        .map(|element| element.html())
        .collect()
}

#[tokio::test]
async fn profile_identity_and_links_fill_the_repository_header() -> Result<()> {
    let (_output, site) = publish(
        "; ga:brandLogo <urn:brand>; ga:identityMark <urn:umbrella>; \
         ga:headerLink <urn:about>",
    )
    .await?;
    let html = tokio::fs::read_to_string(site.join("index.html")).await?;
    let brand = select(
        &html,
        ".repository-identity-row > a.brand-identity",
    );
    assert_eq!(brand.len(), 1);
    assert!(brand[0].contains("aria-label=\"Example Org home\""));
    assert!(brand[0].contains("<span>Example</span>"));
    let src = brand[0]
        .split("src=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        tokio::fs::read_to_string(site.join(src)).await?,
        MARK,
        "the embedded mark is published beside the pages"
    );
    assert_eq!(
        select(
            &html,
            ".repository-identity-row nav[aria-label='Example Org'] a"
        )
        .len(),
        1
    );
    let marks = select(&html, ".identity-marks a.identity-mark img");
    assert_eq!(marks.len(), 1);
    assert!(marks[0].contains("alt=\"Umbrella Body\""));
    assert!(
        !html.contains("theme-ekgf") && !html.contains("omg.org"),
        "no community identity is implied"
    );
    Ok(())
}

#[tokio::test]
async fn repository_header_without_identity_is_one_row() -> Result<()> {
    let (_output, site) = publish("").await?;
    let html = tokio::fs::read_to_string(site.join("index.html")).await?;
    assert!(select(&html, ".repository-identity-row").is_empty());
    let row = select(&html, "header .repository-topbar");
    assert_eq!(row.len(), 1);
    for part in [
        ".repository-wordmark",
        ".primary-navigation",
        ".repository-controls .source-link",
    ] {
        assert_eq!(
            select(&row[0], part).len(),
            1,
            "{part} shares the product row"
        );
    }
    Ok(())
}

/// The wordmark is inset to stand above the entries of the sidebar. A page
/// without a sidebar starts its text at the edge of the frame, so there the
/// wordmark has no inset and stands above the text.
#[tokio::test]
async fn wordmark_has_no_inset_on_a_page_without_a_sidebar() -> Result<()> {
    let (_output, site) = publish("").await?;
    let style = tokio::fs::read_to_string(site.join("style.css")).await?;
    assert!(
        style.contains(".repository-wordmark{") &&
            style.contains("padding-left:14px"),
        "the wordmark is inset above the sidebar"
    );
    assert!(
        style.contains(
            "body:not(:has(.repository-frame>.repository-sidebar)) \
             .repository-topbar>.repository-wordmark{padding-left:0}"
        ),
        "the wordmark of a page without a sidebar has no inset"
    );
    Ok(())
}

/// Where the brand logo and the partner marks of the header link to.
struct HeaderMarks {
    brand:    Vec<String>,
    partners: Vec<String>,
}

impl HeaderMarks {
    async fn of(base: &str, profile: &str) -> Result<Self> {
        let (_output, site) = publish_as(base, profile).await?;
        let html = tokio::fs::read_to_string(site.join("index.html")).await?;
        let document = scraper::Html::parse_document(&html);
        let links = |selector: &str| {
            document
                .select(&scraper::Selector::parse(selector).unwrap())
                .filter_map(|link| link.value().attr("href"))
                .map(str::to_owned)
                .collect()
        };
        Ok(Self {
            brand:    links("header a.brand-identity"),
            partners: links("header a.identity-mark"),
        })
    }
}

#[tokio::test]
async fn an_empty_list_leaves_out_the_partner_marks_only() -> Result<()> {
    // The first two have an umbrella, the last has none.
    for base in ["EkgfTheme", "EkgfProjectTheme", "EkgfSiteTheme"] {
        let plain = HeaderMarks::of(base, "").await?;
        assert_eq!(plain.brand, ["https://ekgf.org/"], "{base}");
        assert_eq!(plain.partners, ["https://www.omg.org/"], "{base}");
        for profile in
            ["; ga:identityMark ()", ". <urn:theme> ga:identityMark ()"]
        {
            let without = HeaderMarks::of(base, profile).await?;
            assert_eq!(without.brand, plain.brand, "{base} {profile}");
            assert!(
                without.partners.is_empty(),
                "{base} {profile}: {:?}",
                without.partners
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn own_marks_replace_those_of_an_umbrella() -> Result<()> {
    let own = HeaderMarks::of("EkgfTheme", "; ga:identityMark <urn:umbrella>")
        .await?;
    assert_eq!(own.brand, ["https://ekgf.org/"]);
    assert_eq!(own.partners, ["https://umbrella.example/"]);

    // The umbrella of the profile is nearer than the list of the theme.
    let nearer = HeaderMarks::of(
        "EkgfTheme",
        "; ga:umbrella <urn:parent> . <urn:parent> a ga:Umbrella; dct:title \
         \"Example\"; ga:brandLogo <urn:brand>; ga:identityMark \
         <urn:umbrella> . <urn:theme> ga:identityMark ()",
    )
    .await?;
    assert_eq!(nearer.brand, ["https://example.org/"]);
    assert_eq!(nearer.partners, ["https://umbrella.example/"]);
    Ok(())
}

#[tokio::test]
async fn invalid_brand_marks_fail() -> Result<()> {
    for extra in [
        "; ga:brandLogo <urn:about>",
        "; ga:brandLogo ()",
        "; ga:brandLogo <urn:brand>, <urn:umbrella>",
    ] {
        assert!(publish(extra).await.is_err(), "{extra}");
    }
    let (_output, site) = publish("; ga:brandLogo <urn:broken> . <urn:broken> a ga:BrandMark; dct:title \"X\"; ga:url \"https://x.example/\"; ga:image \"data:text/html;base64,PGI+\"").await.map(|_| unreachable!()).unwrap_or_else(|_| (tempfile::tempdir().unwrap(), PathBuf::new()));
    assert_eq!(
        site,
        PathBuf::new(),
        "an unsupported data URL is rejected"
    );
    Ok(())
}
