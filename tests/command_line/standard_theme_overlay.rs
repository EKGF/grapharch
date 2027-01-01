//! Each statement of "Customising the standard theme" applied by an
//! overlay-only `.grapharch/project.ttl`, with the generated header tabs,
//! sidebar and footer columns intact.
use {
    anyhow::Result,
    scraper::{Html, Selector},
    std::path::Path,
    tokio::process::Command,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/standard-theme"
);

const PREFIXES: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
                        @prefix dct: <http://purl.org/dc/terms/> .\n";

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The site built from the fixture with `overlay` statements about
/// `<urn:o>`, which is declared the overlay.
struct Built {
    _root: tempfile::TempDir,
    site:  std::path::PathBuf,
}

impl Built {
    async fn new(overlay: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        copy(Path::new(FIXTURE), root.path());
        std::fs::write(
            root.path().join(".grapharch/project.ttl"),
            format!(
                "{PREFIXES}<urn:o> a ga:SiteOverlay ; ga:disableRenderer \
                 ga:OwlClassDiagramRenderer .\n{overlay}\n"
            ),
        )?;
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .arg("build")
            .arg(root.path())
            .arg("--output")
            .arg(root.path().join("output/grapharch"))
            .arg("--offline")
            .arg("--strict")
            .output()
            .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let site = root.path().join("output/grapharch/site");
        Ok(Self { _root: root, site })
    }

    fn home(&self) -> Html {
        Html::parse_document(
            &std::fs::read_to_string(self.site.join("index.html")).unwrap(),
        )
    }

    /// The single `attribute` of `selector` names a published file with the
    /// bytes of the fixture's `source`.
    fn assert_serves(
        &self,
        home: &Html,
        selector: &str,
        attribute: &str,
        source: &str,
    ) {
        let values = attrs(home, selector, attribute);
        assert_eq!(values.len(), 1, "{selector}: {values:?}");
        assert_eq!(
            std::fs::read(self.site.join(&values[0])).unwrap(),
            std::fs::read(Path::new(FIXTURE).join(source)).unwrap(),
            "{selector} serves {source}"
        );
    }

    fn style(&self) -> String {
        std::fs::read_to_string(self.site.join("style.css")).unwrap()
    }

    /// The generated chrome every case keeps.
    fn assert_generated_chrome(&self) {
        let home = self.home();
        // The fixture's ontology file is a data distribution.
        assert_eq!(texts(&home, ".repository-tabs a"), vec![
            "Documentation",
            "Data",
            "Repository",
            "Quality"
        ]);
        assert_eq!(
            texts(&home, ".repository-sidebar .sidebar-heading"),
            Vec::<String>::new()
        );
        let columns = texts(
            &home,
            ".repository-footer .site-footer-grid > * > h2",
        );
        assert_eq!(&columns[..2], ["Documentation", "Resources"]);
        assert!(!columns.iter().any(|column| column == "Repository"));
    }
}

fn texts(document: &Html, selector: &str) -> Vec<String> {
    document
        .select(&Selector::parse(selector).unwrap())
        .map(|element| element.text().collect::<String>().trim().to_owned())
        .collect()
}

fn attrs(document: &Html, selector: &str, name: &str) -> Vec<String> {
    document
        .select(&Selector::parse(selector).unwrap())
        .filter_map(|element| element.value().attr(name).map(str::to_owned))
        .collect()
}

const BRAND: &str = "<urn:o> ga:theme <urn:t> .\n<urn:t> a ga:Theme ; \
                     ga:baseTheme ga:RepositoryTheme ;";

#[tokio::test]
async fn colour_tokens_and_a_dark_variant_restyle_the_layout() -> Result<()> {
    let built = Built::new(&format!(
        "{BRAND} ga:accent \"#0b6e4f\" ; ga:linkColor \"accent\" ; \
         ga:headingColor \"#123456\" ; ga:headerBackground \"#f4f7f5\" ; \
         ga:footerBackground \"#10302a\" ; ga:footerColor \"#e8f0ec\" ; \
         ga:darkVariant <urn:dark> .\n<urn:dark> ga:accent \"#7fd1b0\" ; \
         ga:headerBackground \"#101614\" ."
    ))
    .await?;
    let style = built.style();
    for value in [
        "--accent:#0b6e4f",
        "--heading:#123456",
        "--header-bg:#f4f7f5",
        "--footer-bg:#10302a",
        "--footer-text:#e8f0ec",
    ] {
        assert!(style.contains(value), "{value}");
    }
    let dark = style
        .split("@media (prefers-color-scheme:dark){")
        .nth(1)
        .expect("dark variant block");
    assert!(
        dark.contains("--accent:#7fd1b0") &&
            dark.contains("--header-bg:#101614")
    );
    built.assert_generated_chrome();
    Ok(())
}

#[tokio::test]
async fn typography_tokens_set_font_size_and_width() -> Result<()> {
    let built = Built::new(&format!(
        "{BRAND} ga:screenFont \"Georgia, serif\" ; ga:screenBodySize \
         \"17px\" ; ga:contentWidth \"60rem\" ."
    ))
    .await?;
    let style = built.style();
    assert!(style.contains("Georgia"), "font stack");
    assert!(style.contains("--body-size:17px"));
    assert!(style.contains("--content-width:60rem"));
    built.assert_generated_chrome();
    Ok(())
}

#[tokio::test]
async fn brand_logo_identity_mark_favicon_title_and_tagline() -> Result<()> {
    let built = Built::new(
        "<urn:o> dct:title \"Harbour Docs\" ; ga:tagline \"Moor with \
         confidence\" ; ga:favicon \"docs/assets/favicon.svg\" ; \
         ga:brandLogo <urn:logo> ; ga:identityMark <urn:mark> .\n<urn:logo> a \
         ga:BrandMark ; dct:title \"Harbour\" ; ga:url \"./\" ; ga:image \
         \"docs/assets/logo.svg\" .\n<urn:mark> a ga:BrandMark ; dct:title \
         \"Umbrella\" ; ga:url \"https://umbrella.example/\" ; ga:image \
         \"docs/assets/umbrella.svg\" ; ga:order 1 ; ga:edgeAnchor 0.5 .",
    )
    .await?;
    let home = built.home();
    assert_eq!(
        texts(&home, ".repository-topbar .repository-wordmark"),
        vec!["Harbour Docs"]
    );
    assert_eq!(texts(&home, ".repository-tagline"), vec![
        "Moor with confidence"
    ]);
    built.assert_serves(
        &home,
        "link[rel=icon]",
        "href",
        "docs/assets/favicon.svg",
    );
    built.assert_serves(
        &home,
        ".brand-identity img",
        "src",
        "docs/assets/logo.svg",
    );
    assert_eq!(attrs(&home, ".identity-marks a", "href"), vec![
        "https://umbrella.example/"
    ]);
    built.assert_serves(
        &home,
        ".identity-marks img",
        "src",
        "docs/assets/umbrella.svg",
    );
    built.assert_generated_chrome();
    Ok(())
}

#[tokio::test]
async fn header_links_footer_additions_and_the_credit_switch() -> Result<()> {
    let built = Built::new(
        "<urn:o> ga:headerLink <urn:blog> ; ga:footerGroup <urn:contact> ; \
         ga:footerNote <urn:note> ; dct:rights \"Copyright 2026 Example\" ; \
         ga:socialLink <urn:gh> .\n<urn:blog> \
         dct:title \"Blog\" ; ga:url \"https://example.org/blog/\" ; ga:order \
         1 .\n<urn:contact> dct:title \"Contact\" ; ga:order 1 ; \
         dct:description \"Write to the harbour master.\" .\n<urn:note> \
         ga:order 1 ; dct:description \"Built from *example* sources.\" \
         .\n<urn:gh> ga:url \"https://github.com/example\" ; ga:iconName \
         \"github\" ; ga:order 1 .",
    )
    .await?;
    let home = built.home();
    assert_eq!(
        attrs(&home, ".repository-identity-row nav a", "href"),
        vec!["https://example.org/blog/"]
    );
    assert!(
        texts(
            &home,
            ".repository-footer .site-footer-grid > * > h2"
        )
        .contains(&"Contact".into())
    );
    assert_eq!(texts(&home, ".site-footer-rights"), vec![
        "Copyright 2026 Example"
    ]);
    assert_eq!(texts(&home, ".site-footer-note"), vec![
        "Built from example sources."
    ]);
    assert_eq!(
        attrs(&home, ".site-footer-social a", "href"),
        vec!["https://github.com/example"]
    );
    assert_eq!(
        texts(&home, ".site-footer-credit").len(),
        1,
        "the GraphArch credit cannot be turned off"
    );
    built.assert_generated_chrome();
    Ok(())
}

const FOOTER_DESCRIPTION: &str = ".repository-footer .repository-footer-brand \
                                  .repository-footer-description";

#[tokio::test]
async fn the_footer_describes_the_project_under_its_name() -> Result<()> {
    for (overlay, expected) in [
        ("", vec!["A harbour of example documentation"]),
        (
            "<urn:o> dct:description \"Ships & <b>berths</b>\" .",
            vec!["Ships & <b>berths</b>"],
        ),
        (
            "<urn:o> ga:tagline \"Moor with confidence\" .",
            vec!["Moor with confidence"],
        ),
        ("<urn:o> ga:footerDescription false .", vec![]),
        // A footer of the project's own is shown as it is declared.
        (
            "<urn:o> ga:siteFooter <urn:f> .\n<urn:f> a ga:SiteFooter ; \
             ga:footerGroup <urn:g> .\n<urn:g> dct:title \"About\" ; ga:order \
             1 ; dct:description \"A quay.\" .",
            vec![],
        ),
    ] {
        let built = Built::new(overlay).await?;
        assert_eq!(
            texts(&built.home(), FOOTER_DESCRIPTION),
            expected,
            "{overlay}"
        );
        let site = built.site.join("index.html");
        let own = std::fs::read_to_string(site)?;
        assert_eq!(
            own.contains("repository-footer-description"),
            !expected.is_empty(),
            "{overlay}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn without_a_manifest_the_footer_shows_the_opening_of_the_readme()
-> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::write(
        root.path().join("README.md"),
        "# Quay\n\nA quay for *small* boats.\n\nMore about it.\n",
    )?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.path())
        .arg("--output")
        .arg(root.path().join("output/grapharch"))
        .arg("--offline")
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let home = Html::parse_document(&std::fs::read_to_string(
        root.path().join("output/grapharch/site/index.html"),
    )?);
    assert_eq!(texts(&home, FOOTER_DESCRIPTION), vec![
        "A quay for small boats."
    ]);
    Ok(())
}

#[tokio::test]
async fn conventional_logo_and_favicon_are_adopted() -> Result<()> {
    let built = Built::new("").await?;
    let home = built.home();
    built.assert_serves(
        &home,
        ".brand-identity img",
        "src",
        "docs/assets/logo.svg",
    );
    built.assert_serves(
        &home,
        "link[rel=icon]",
        "href",
        "docs/assets/favicon.svg",
    );
    built.assert_generated_chrome();
    Ok(())
}

#[tokio::test]
async fn brand_discovery_is_overridable_and_switchable_off() -> Result<()> {
    let off = Built::new("<urn:o> ga:discoverBrandAssets false .").await?;
    let home = off.home();
    assert!(attrs(&home, ".brand-identity img", "src").is_empty());
    assert_eq!(attrs(&home, "link[rel=icon]", "href"), vec![
        "data:,"
    ]);
    let own =
        Built::new("<urn:o> ga:favicon \"docs/assets/umbrella.svg\" .").await?;
    let home = own.home();
    own.assert_serves(
        &home,
        "link[rel=icon]",
        "href",
        "docs/assets/umbrella.svg",
    );
    own.assert_serves(
        &home,
        ".brand-identity img",
        "src",
        "docs/assets/logo.svg",
    );
    Ok(())
}
