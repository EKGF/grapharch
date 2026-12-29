//! The row of the organization above the header of a website whose repository
//! is in a family, built by the program itself against a mock of GitHub.
use {
    super::family_menu::{Built, Owner, texts},
    anyhow::Result,
};

const ROW: &str = "header .umbrella-bar";
const EKGF_ROW: &str = "header .umbrella-bar a[href='https://ekgf.org/']";

/// An umbrella that the owner states in its families file.
const UMBRELLA: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<https://github.com/Example> ga:umbrella <urn:o:umbrella> .
<urn:o:umbrella> a ga:Umbrella ; dct:title "The Harbour" ;
    ga:brandLogo <urn:o:brand> ; ga:headerLink <urn:o:about> .
<urn:o:brand> a ga:BrandMark ; dct:title "The Harbour" ; ga:wordmark "Harbour" ;
    ga:url "https://harbour.example/" ;
    ga:image "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=" .
<urn:o:about> dct:title "About" ; ga:url "https://harbour.example/about/" ; ga:order 1 .
"#;

/// The same umbrella of a project itself, with another title.
const OWN: &str = r#"; ga:umbrella <urn:o:umbrella> .
<urn:o:umbrella> a ga:Umbrella ; dct:title "Mine" ; ga:brandLogo <urn:o:brand> .
<urn:o:brand> a ga:BrandMark ; dct:title "Mine" ; ga:wordmark "Mine" ;
    ga:url "https://mine.example/" ;
    ga:image "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=" "#;

/// The themes whose header has the row above it.
const PLAIN_THEMES: [&str; 3] = [
    "",
    "; ga:theme ga:RepositoryTheme",
    "; ga:theme ga:ReaderTheme",
];

fn count(page: &scraper::Html, selector: &str) -> usize {
    texts(page, selector).len()
}

fn link(page: &scraper::Html, selector: &str) -> Option<String> {
    page.select(&scraper::Selector::parse(selector).unwrap())
        .next()?
        .value()
        .attr("href")
        .map(str::to_owned)
}

async fn issues(built: &Built) -> Result<String> {
    Ok(texts(&built.page("quality-issues.html").await?, "main").concat())
}

#[tokio::test]
async fn a_repository_in_a_family_has_the_row_of_its_organization() -> Result<()>
{
    for theme in PLAIN_THEMES {
        let built =
            Built::of(Owner::stating(""), "", theme, &["--strict"]).await?;
        for route in ["index.html", "guide/start/index.html"] {
            let page = built.page(route).await?;
            assert_eq!(count(&page, ROW), 1, "{theme} {route}");
            let name = "header .umbrella-bar a.umbrella-name";
            assert_eq!(texts(&page, name), ["Harbour & Co"]);
            assert_eq!(
                link(&page, name).as_deref(),
                Some("https://harbour.example/")
            );
            // The row comes before the title of the website.
            assert_eq!(
                count(&page, "header .umbrella-bar ~ .repository-topbar"),
                1
            );
            // Each family leads to its part of the menu.
            let families = "header .umbrella-links a";
            assert_eq!(texts(&page, families), ["Books", "Tools"]);
            let anchor = link(&page, families).unwrap();
            assert_eq!(
                texts(
                    &page,
                    &format!(".family-menu details{anchor} > summary")
                ),
                ["Books"]
            );
            assert!(texts(&page, "header .umbrella-bar img").is_empty());
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_organization_without_a_website_or_name_has_its_github_page()
-> Result<()> {
    for website in [None, Some(""), Some("ftp://harbour.example/")] {
        let owner = Owner { name: None, website, ..Owner::stating("") };
        let page = Built::of(owner, "", "", &[]).await?;
        let page = page.page("index.html").await?;
        let name = "header a.umbrella-name";
        assert_eq!(texts(&page, name), ["Example"]);
        assert_eq!(
            link(&page, name).as_deref(),
            Some("https://github.com/Example")
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_umbrella_of_the_organization_comes_before_the_simple_row()
-> Result<()> {
    let built =
        Built::of(Owner::stating(UMBRELLA), "", "", &["--strict"]).await?;
    let page = built.page("index.html").await?;
    assert_eq!(count(&page, ROW), 1);
    assert_eq!(
        texts(&page, "header .umbrella-bar .brand-identity"),
        ["Harbour"]
    );
    assert_eq!(texts(&page, "header .umbrella-links a"), [
        "About"
    ]);
    assert_eq!(count(&page, "header .umbrella-name"), 0);
    assert_eq!(count(&page, ".family-menu"), 1);
    Ok(())
}

#[tokio::test]
async fn what_a_project_states_comes_first() -> Result<()> {
    // It names the same resource as the organization, and says otherwise.
    let built = Built::of(Owner::stating(UMBRELLA), "", OWN, &[]).await?;
    let page = built.page("index.html").await?;
    assert_eq!(count(&page, ROW), 1);
    assert_eq!(
        texts(&page, "header .umbrella-bar .brand-identity"),
        ["Mine"]
    );
    // An organization identity of its own is a row above the title already.
    let brand = OWN.replace("ga:umbrella <urn:o:umbrella>", "ga:tagline \"T\"");
    let brand = brand.replacen(
        "; ga:tagline",
        "; ga:brandLogo <urn:o:brand> ; ga:tagline",
        1,
    );
    let built = Built::of(Owner::stating(""), "", &brand, &[]).await?;
    let page = built.page("index.html").await?;
    assert_eq!(count(&page, ROW), 0);
    assert_eq!(count(&page, "header .repository-identity-row"), 1);
    Ok(())
}

#[tokio::test]
async fn an_empty_list_turns_the_row_off() -> Result<()> {
    let off = "<https://github.com/example> \
               <https://ekgf.org/ontology/grapharch#umbrella> () .";
    for (families, profile) in [
        ("", "; ga:umbrella ()"),
        (UMBRELLA, "; ga:umbrella ()"),
        (off, ""),
        ("", "; ga:theme ga:EkgfTheme ; ga:umbrella ()"),
        (
            "",
            "; ga:theme ga:EkgfProjectTheme ; ga:umbrella ()",
        ),
    ] {
        let built = Built::of(Owner::stating(families), "", profile, &[
            "--strict",
        ])
        .await?;
        let page = built.page("index.html").await?;
        assert_eq!(count(&page, ROW), 0, "{families} {profile}");
        // Then the menu is beside the title of the website.
        assert_eq!(
            count(
                &page,
                ":is(.site-title, .repository-wordmark) + .family-menu"
            ),
            1,
            "{families} {profile}"
        );
        // The header itself is the same as beneath a row.
        if profile.contains("Ekgf") {
            assert_eq!(texts(&page, "header > .site-bar .site-title"), [
                "Tool"
            ]);
            assert_eq!(count(&page, "header > div"), 1, "{profile}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_theme_with_a_row_keeps_exactly_that_one() -> Result<()> {
    for theme in ["EkgfTheme", "EkgfProjectTheme"] {
        for families in ["", UMBRELLA] {
            let built = Built::of(
                Owner::stating(families),
                "",
                &format!("; ga:theme ga:{theme}"),
                &[],
            )
            .await?;
            let page = built.page("index.html").await?;
            assert_eq!(count(&page, ROW), 1, "{theme}");
            assert_eq!(count(&page, EKGF_ROW), 1, "{theme}");
            assert_eq!(texts(&page, "header .umbrella-links a"), [
                "About",
                "Quadrants",
                "Resources",
                "Membership",
                "Contact"
            ]);
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_website_of_the_organization_has_no_row() -> Result<()> {
    let address = "; ga:publicationUrl <https://harbour.example/>";
    for (project, profile) in
        [(address, ""), ("", "; ga:theme ga:EkgfSiteTheme")]
    {
        let built = Built::of(Owner::stating(UMBRELLA), project, profile, &[
            "--strict",
        ])
        .await?;
        let page = built.page("index.html").await?;
        assert_eq!(count(&page, ROW), 0, "{project} {profile}");
    }
    Ok(())
}

#[tokio::test]
async fn an_unusable_umbrella_of_the_organization_never_ends_the_build()
-> Result<()> {
    let broken: [&'static str; 4] = [
        // Nothing describes it.
        "<https://github.com/example> \
         <https://ekgf.org/ontology/grapharch#umbrella> <urn:o:none> .",
        "<https://github.com/example> \
         <https://ekgf.org/ontology/grapharch#umbrella> \"text\" .",
        // It has no brand logo.
        "<https://github.com/example> \
         <https://ekgf.org/ontology/grapharch#umbrella> <urn:o:u> . <urn:o:u> \
         a <https://ekgf.org/ontology/grapharch#Umbrella> ; \
         <http://purl.org/dc/terms/title> \"The Harbour\" .",
        // Its image is a file of another repository.
        UMBRELLA
            .replace("data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=", "logo.svg")
            .leak(),
    ];
    for families in broken {
        let built =
            Built::of(Owner::stating(families), "", "", &["--strict"]).await?;
        let page = built.page("index.html").await?;
        assert_eq!(
            texts(&page, "header a.umbrella-name"),
            ["Harbour & Co"],
            "{families}"
        );
        let issues = issues(&built).await?;
        assert!(
            issues.contains("umbrella of Harbour & Co"),
            "{families}: {issues}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn without_a_family_or_an_answer_there_is_no_row() -> Result<()> {
    let without = Owner { families: None, ..Owner::stating("") };
    for (owner, arguments) in
        [(without, &[][..]), (Owner::stating(""), &["--offline"][..])]
    {
        let built = Built::of(owner, "", "", arguments).await?;
        let page = built.page("index.html").await?;
        assert_eq!(count(&page, ROW), 0, "{arguments:?}");
    }
    Ok(())
}

#[tokio::test]
async fn the_row_of_a_public_website_names_no_hidden_family() -> Result<()> {
    // Only a private repository is in this family.
    let families = "<urn:secret> a artgov:Family ; rdfs:label \"Vaults\" . ";
    let built = Built::of(Owner::stating(families), "", "", &[]).await?;
    let page = built.page("index.html").await?;
    assert_eq!(texts(&page, "header .umbrella-links a"), [
        "Books", "Tools"
    ]);
    for name in ["vault-hidden", "safe-hidden", "ledger-inside"] {
        assert!(built.holding(name).await?.is_empty(), "{name}");
    }
    Ok(())
}
